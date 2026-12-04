//! The ingest end to end: a real directory of Rust goes in, a populated store
//! and one JSON object come out, and every span the store holds points inside
//! the file it names.

use std::fs;
use std::path::{Path, PathBuf};

use flat_store::{measure, measure_with_store};

fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "flat-store-ingest-{}-{name}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in files {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
    root
}

const LIB: &str = r#"//! a crate
pub mod inner;

pub struct Point<T> {
    pub x: T,
    pub y: T,
}

pub trait Norm {
    fn norm(&self) -> u64;
}

impl Norm for Point<u64> {
    fn norm(&self) -> u64 {
        let a = self.x * self.y;
        a
    }
}

#[inline]
pub fn helper(v: u64) -> u64 {
    let s = v + 1;
    s * 2
}

macro_rules! keep_out {
    ($name:ident) => {
        pub fn $name() -> u64 {
            let hidden = 0;
            hidden
        }
    };
}

keep_out!(generated);
"#;

const INNER: &str = r#"pub fn run() -> u64 {
    let p = crate::Point { x: 1u64, y: 2u64 };
    crate::helper(crate::Norm::norm(&p))
}
"#;

#[test]
fn the_store_holds_what_the_source_contains() {
    let root = tree("fills", &[("src/lib.rs", LIB), ("src/inner.rs", INNER)]);
    let (store, report) = measure_with_store(&root).expect("ingest");
    let counts = report.counts;

    assert_eq!(report.files, 2);
    assert_eq!(
        counts.items, 9,
        "mod, struct, trait, the trait's fn declaration, impl, its fn, helper, run, macro"
    );
    assert_eq!(counts.adts, 1);
    assert_eq!(counts.traits, 1);
    assert_eq!(counts.impls, 1);
    assert_eq!(counts.fns, 4, "the fn the macro would expand is invisible");
    assert_eq!(counts.fn_decls, 1, "`fn norm(&self) -> u64;` in the trait");
    assert_eq!(counts.bodies, counts.fns - counts.fn_decls);
    assert_eq!(report.bodies, counts.bodies);
    assert!(counts.macro_tokens > 0, "the macro body is hidden");
    assert_eq!(counts.locals, 3, "`a`, `s`, `p`");

    let store_counts = store.counts();
    assert_eq!(store_counts.bodies as u64, counts.bodies);
    assert_eq!(store_counts.stmts, counts.stmts as usize);
    assert_eq!(store_counts.locals, counts.locals as usize);
    assert_eq!(store_counts.scopes, counts.blocks as usize);
    assert_eq!(store_counts.hir, counts.nodes() as usize);
    assert_eq!(store_counts.sigs, counts.fns as usize);
    assert_eq!(store_counts.defs, counts.items as usize);
    assert!(report.reserved_bytes > 0);
    assert!(report.reserved_bytes >= report.payload_bytes);
    assert!(report.body_arena_bytes > 0);
}

#[test]
fn every_span_points_inside_the_file_it_names() {
    let root = tree("spans", &[("src/lib.rs", LIB), ("src/inner.rs", INNER)]);
    let (store, report) = measure_with_store(&root).expect("ingest");
    let mut checked = 0usize;
    for (_id, hir) in store.hir_nodes() {
        let len = store.file_len(hir.span.file_id());
        assert!(
            hir.span.end() <= len,
            "span {}..{} is outside a {len} byte file ({:?})",
            hir.span.lo,
            hir.span.end(),
            store.file_path(hir.span.file_id())
        );
        checked += 1;
    }
    assert_eq!(checked as u64, report.counts.nodes());
}

#[test]
fn every_counted_arena_is_reserved_to_its_count() {
    // The ingest counts the tree before it fills it, and every arena that takes
    // one row per counted structure is reserved to that count: the row can never
    // hold more than it was counted for, and the HIR row holds exactly its nodes.
    let root = tree("arena-plan", &[("src/lib.rs", LIB), ("src/inner.rs", INNER)]);
    let report = measure(&root).expect("ingest");
    let counts = &report.counts;
    let planned = [
        ("defs", counts.items),
        ("sigs", counts.fns),
        ("impls", counts.impls),
        ("preds", counts.preds),
        ("hir", counts.nodes()),
        ("bodies", counts.bodies),
        ("stmts", counts.stmts),
        ("locals", counts.locals),
        ("scopes", counts.blocks),
        ("files", report.files),
    ];
    for (name, rows) in planned {
        let (_, stats) = report
            .arenas
            .iter()
            .find(|(arena, _)| *arena == name)
            .copied()
            .unwrap_or_else(|| panic!("the report carries no {name} arena"));
        let width = stats.len_bytes / stats.entries.max(1);
        assert!(
            stats.entries as u64 <= rows,
            "{name}: {} rows pushed over {rows} counted",
            stats.entries
        );
        assert!(
            stats.capacity_bytes <= rows as usize * width,
            "{name}: reserved {} B over a counted {rows} rows of {width} B",
            stats.capacity_bytes
        );
    }
    let (_, hir) = report.arenas.iter().find(|(name, _)| *name == "hir").copied().unwrap();
    assert_eq!(hir.entries as u64, counts.nodes());
    assert_eq!(
        hir.capacity_bytes, hir.len_bytes,
        "the HIR row reserved {} B over {} B held",
        hir.capacity_bytes, hir.len_bytes
    );
}

#[test]
fn the_report_carries_each_row_as_held_and_reserved_bytes() {
    let root = tree("rows", &[("src/lib.rs", LIB)]);
    let report = measure(&root).expect("ingest");
    let names: Vec<&str> = report.reserved_rows.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        ["files", "body", "hir", "types", "preds", "def_index", "strings"],
        "the budget rows partition the reservation"
    );
    let json = report.to_json();
    assert!(json.contains("\"reserved_by_row\":{"), "{json}");
    for (name, row) in &report.reserved_rows {
        assert!(
            row.reserved_bytes >= row.len_bytes,
            "{name}: reserved {} B under the {} B it holds",
            row.reserved_bytes,
            row.len_bytes
        );
    }
    // The pair rows are the same rows the fits multiply, computed in two places:
    // a row that disagreed with `hir_bytes` would be a second claim.
    for (name, row) in &report.reserved_rows {
        let reserved = match *name {
            "files" => report.files_bytes,
            "body" => report.body_arena_bytes,
            "hir" => report.hir_bytes,
            "types" => report.type_arena_bytes,
            "preds" => report.preds_bytes,
            "def_index" => report.def_index_bytes,
            _ => report.strings_bytes,
        };
        assert_eq!(
            row.reserved_bytes, reserved,
            "{name}: the pair row and the row the fit multiplies disagree"
        );
    }
    // The rows whose arena the ingest reserves to its count hold exactly what
    // they reserved; the interned rows keep the table's growth and say so.
    for (name, row) in &report.reserved_rows {
        if ["files", "body", "hir", "preds"].contains(name) {
            assert_eq!(
                row.reserved_bytes, row.len_bytes,
                "{name} is counted and should be reserved exactly"
            );
        }
    }
}

#[test]
fn the_report_is_one_json_object_and_says_what_it_cannot_see() {
    let root = tree("json", &[("src/lib.rs", LIB)]);
    let report = measure(&root).expect("ingest");
    let json = report.to_json();
    assert!(json.starts_with('{') && json.ends_with('}'));
    assert!(
        !json.contains("NaN") && !json.contains(":inf") && !json.contains("-inf"),
        "a report never carries a non-finite number"
    );
    // Every key `scripts/real_source.py` reads: REQUIRED_POINT_KEYS there is
    // this list, and the driver's schema test drops each one in turn to prove
    // the check fails rather than the table losing a row.
    for key in [
        "\"lines\":",
        "\"items\":",
        "\"bodies\":",
        "\"body_arena_bytes\":",
        "\"body_bytes_per_line\":",
        "\"body_arena_bytes_per_body\":",
        "\"hir_arena_bytes\":",
        "\"hir_bytes_per_line\":",
        "\"hir_bytes_per_node\":",
        "\"hir_arena_bytes_scaled\":",
        "\"hir_bytes_per_line_scaled\":",
        "\"hir_bytes_per_node_scaled\":",
        "\"hir_nodes_without_paths\":",
        "\"type_arena_bytes\":",
        "\"type_bytes_per_line\":",
        "\"preds_bytes\":",
        "\"preds_bytes_per_line\":",
        "\"def_index_bytes\":",
        "\"def_index_bytes_per_line\":",
        "\"files_bytes\":",
        "\"files_bytes_per_line\":",
        "\"strings_bytes\":",
        "\"strings_bytes_per_line\":",
        "\"reserved_bytes\":",
        "\"reserved_bytes_per_line\":",
        "\"stmts_per_body\":",
        "\"locals_per_body\":",
        "\"scopes_per_body\":",
        "\"raw_fn_keywords\":",
        "\"raw_lets\":",
        "\"fn_keywords_attributed\":",
        "\"unattributed_fns\":",
        "\"unattributed_lets\":",
        "\"fn_keywords_reconcile\":",
        "\"let_keywords_reconcile\":",
        "\"bodies_per_mloc\":",
        "\"unseen_token_share\":",
        "\"unseen\":[",
        "\"peak_rss_kb\":",
        "\"store\":{",
    ] {
        assert!(json.contains(key), "the report has no {key}");
    }
    assert!(
        json.contains("\"types\":") && json.contains("\"store\":"),
        "the driver divides the type row by the store's `types`"
    );
    assert!(json.contains("macro bodies and macro invocations"));
    // No tabs or newlines can escape a JSON string unescaped.
    assert!(!json
        .trim_start_matches('{')
        .trim_end_matches('}')
        .contains('\n'));
}

#[test]
fn the_same_tree_measures_the_same_bytes_twice() {
    let root = tree("twice", &[("src/lib.rs", LIB), ("src/inner.rs", INNER)]);
    let first = measure(&root).expect("ingest");
    let second = measure(&root).expect("ingest");
    assert_eq!(first.counts, second.counts);
    assert_eq!(first.lines, second.lines);
    assert_eq!(first.source_bytes, second.source_bytes);
    assert_eq!(first.reserved_bytes, second.reserved_bytes);
    assert_eq!(first.preds_bytes, second.preds_bytes);
    assert_eq!(first.def_index_bytes, second.def_index_bytes);
    assert_eq!(first.strings_bytes, second.strings_bytes);
    assert_eq!(first.arenas.len(), second.arenas.len());
    for ((name_a, a), (name_b, b)) in first.arenas.iter().zip(second.arenas.iter()) {
        assert_eq!(name_a, name_b);
        assert_eq!(a.entries, b.entries);
        assert_eq!(a.len_bytes, b.len_bytes);
    }
}

#[test]
fn a_file_with_no_rust_still_reports_cleanly() {
    let root = tree("empty", &[("src/lib.rs", "")]);
    let report = measure(&root).expect("ingest");
    assert_eq!(report.files, 1);
    assert_eq!(report.lines, 0);
    assert_eq!(report.bodies, 0);
    assert_eq!(report.bodies_per_mloc(), 0.0);
    assert_eq!(report.body_arena_bytes_per_body(), 0.0);
    report.to_json();
}

#[test]
fn a_missing_root_is_an_error_not_a_panic() {
    let missing = std::env::temp_dir().join("flat-store-ingest-does-not-exist");
    let _ = fs::remove_dir_all(&missing);
    assert!(measure(Path::new(&missing)).is_err());
}

#[test]
fn a_non_ascii_root_survives_the_json() {
    let root = tree("café-日本語", &[("src/lib.rs", LIB)]);
    let report = measure(&root).expect("ingest");
    let json = report.to_json();
    assert!(
        json.contains("café-日本語"),
        "the root is written back as the same characters, not per-byte mojibake"
    );
    assert!(
        !json.contains("Ã"),
        "no UTF-8 byte was widened into a char one at a time"
    );
    assert_eq!(report.root, root.to_string_lossy());
}

#[test]
fn the_arena_rows_partition_the_reservation() {
    let root = tree("rows", &[("src/lib.rs", LIB), ("src/inner.rs", INNER)]);
    let report = measure(&root).expect("ingest");
    let rows = report.files_bytes
        + report.body_arena_bytes
        + report.hir_bytes
        + report.type_arena_bytes
        + report.preds_bytes
        + report.def_index_bytes
        + report.strings_bytes;
    assert_eq!(
        rows, report.reserved_bytes,
        "every reserved byte sits in exactly one row, or the total is missing one"
    );
    assert!(
        report.hir_bytes_scaled() <= report.hir_bytes,
        "folding a path into its expression never adds bytes"
    );
    assert!(
        report.arg_bytes > 0 && report.arg_bytes <= report.type_arena_bytes,
        "the arg arenas are part of the type row, not beside it"
    );
}

#[test]
fn every_raw_fn_and_let_keyword_is_attributed() {
    let src = "// fn commented(a: u8) {}\n/* let x = 1; */\n\
               type P = fn(u8) -> u8;\nmacro_rules! m { () => { fn hidden() {} } }\n\
               fn real(p: P) { let y = p(1); }\n";
    let root = tree("attribution", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert!(report.comment_fns > 0, "the comment holds an `fn`");
    assert!(report.comment_lets > 0, "the comment holds a `let`");
    assert!(report.fn_ptrs > 0, "`fn(u8) -> u8` is a pointer type");
    assert!(
        report.fn_keywords_reconcile(),
        "raw {}, attributed {}",
        report.raw_fn_keywords,
        report.fn_keywords_attributed()
    );
    assert!(
        report.let_keywords_reconcile(),
        "raw {}, attributed {}",
        report.raw_lets,
        report.let_keywords_attributed()
    );
    // The two assertions above are the reconcile: repeating them as equality
    // against the raw count is the same check twice, so they are not repeated.
}

#[test]
fn a_keyword_no_row_claims_fails_the_reconcile() {
    // A `fn` in a position none of the rows claim: the sum comes up short and
    // the check says so, which is the whole point of counting it exactly.
    let root = tree("short", &[("src/lib.rs", "fn f() { let x = 1; }\n")]);
    let (_, mut report) = measure_with_store(&root).expect("ingest");
    assert!(report.fn_keywords_reconcile());
    report.raw_fn_keywords += 1;
    assert!(
        !report.fn_keywords_reconcile(),
        "a raw keyword with no row is a failure, not a rounded check"
    );
}

#[test]
fn a_keyword_sits_in_exactly_one_attribution_bucket() {
    // The reviewer's case: a `fn(u8)` in a comment is a comment, not a pointer,
    // and the raw count sees it once.
    let src = "// fn(u8)\nfn f() {}\n";
    let root = tree("buckets", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(report.raw_fn_keywords, 2);
    assert_eq!(report.comment_fns, 1);
    assert_eq!(
        report.fn_ptrs, 0,
        "a commented pointer is a comment and nothing else"
    );
    assert!(report.fn_keywords_reconcile());

    // A pointer inside a skipped macro body is hidden, not a pointer row.
    let src = "macro_rules! m { () => { type P = fn(u8); } }\n";
    let root = tree("buckets-macro", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert!(report.counts.hidden_fns > 0, "the macro's `fn` is hidden");
    assert_eq!(report.fn_ptrs, 0, "and it is not also a function pointer");
    assert!(report.fn_keywords_reconcile());

    // A keyword inside a string literal is a literal, not code.
    let src = "fn f() { let s = \"fn let\"; }\n";
    let root = tree("buckets-literal", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(report.literal_fns, 1);
    assert_eq!(report.literal_lets, 1);
    assert!(report.fn_keywords_reconcile());
    assert!(report.let_keywords_reconcile());
}

#[test]
fn trivia_inside_a_skipped_macro_group_is_attributed() {
    // The group's code keywords are hidden; the comment and the string inside
    // it belong to the comment and literal rows, or to no row at all.
    let src = "macro_rules! m { () => { // fn in a comment\n let x = \"fn let\"; } }\nfn f() {}\n";
    let root = tree("macro-trivia", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(report.counts.hidden_lets, 1, "the macro's `let` is hidden");
    assert_eq!(report.comment_fns, 1);
    assert_eq!(report.literal_fns, 1);
    assert_eq!(report.literal_lets, 1);
    assert!(
        report.fn_keywords_reconcile(),
        "raw {}, attributed {}",
        report.raw_fn_keywords,
        report.fn_keywords_attributed()
    );
    assert!(
        report.let_keywords_reconcile(),
        "raw {}, attributed {}",
        report.raw_lets,
        report.let_keywords_attributed()
    );
}

#[test]
fn an_identifier_ending_in_fn_is_not_a_function_pointer() {
    let src = "fn myfn() {}\n";
    let root = tree("suffix", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(report.raw_fn_keywords, 1);
    assert_eq!(
        report.fn_ptrs, 0,
        "`myfn(` is one keyword and it is an item"
    );
    assert!(report.fn_keywords_reconcile());

    // A real pointer next to an item still lands in its own row.
    let src = "fn myfn() {}\ntype P = fn();\n";
    let root = tree("suffix-pointer", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(report.fn_ptrs, 1);
    assert!(report.fn_keywords_reconcile());
}

#[test]
fn a_quoted_delimiter_does_not_run_a_macro_to_eof() {
    let src = "macro_rules! m { ($s:literal) => {} }\nm!(\"(\");\ntype P = fn();\n";
    let root = tree("quoted-delim", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(
        report.fn_ptrs, 1,
        "the pointer after the invocation is code, not macro text"
    );
    assert!(report.fn_keywords_reconcile());
    assert_eq!(report.literal_fns, 0, "the quoted paren holds no keyword");
}

#[test]
fn a_raw_string_prefix_is_a_literal_before_it_is_an_identifier() {
    let src = "const S: &str = r\"C:\\\";\nfn f() {}\n";
    let root = tree("raw-string", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(report.raw_fn_keywords, 1);
    assert_eq!(
        report.literal_fns, 0,
        "the backslash does not escape the closing quote"
    );
    assert_eq!(report.counts.fns, 1);
    assert!(report.fn_keywords_reconcile());
}

#[test]
fn a_keyword_in_a_const_initializer_is_a_local_not_a_gap() {
    // The body machine enters a `const` initializer's braces, so its `let` is a
    // local and the reconcile holds. The residue this row exists for is a
    // construct the counter does not yet model, not this one.
    let src = "const X: u8 = { let y = 1; y };\nfn f() {}\n";
    let root = tree("const-init", &[("src/lib.rs", src)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(report.raw_lets, 1);
    assert_eq!(report.let_keywords_attributed(), 1);
    assert_eq!(report.unattributed_lets(), 0);
    assert!(report.let_keywords_reconcile());
    assert!(report.fn_keywords_reconcile());
}

#[test]
fn the_residue_row_is_what_each_share_row_does_not_claim() {
    let root = tree("residue", &[("src/lib.rs", LIB), ("src/inner.rs", INNER)]);
    let report = measure(&root).expect("ingest");
    assert_eq!(
        report.fn_keywords_attributed() + report.unattributed_fns(),
        report.raw_fn_keywords,
        "every raw `fn` is in a row or in the residue, never neither"
    );
    assert_eq!(
        report.let_keywords_attributed() + report.unattributed_lets(),
        report.raw_lets,
        "every raw `let` is in a row or in the residue, never neither"
    );
    assert_eq!(
        report.fn_keywords_reconcile(),
        report.unattributed_fns() == 0
    );
}
