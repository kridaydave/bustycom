//! The store's round trip: what the counter read is what the store holds, and
//! what the store holds is what its byte image decodes back to.
//!
//! Each test drives the real ingest over a real tree — no hand-built arena rows
//! — and diffs the store's canonical render against the ingest's audit log. The
//! bound tests are the escape rows: a span wider than the packed `u16`, a tree
//! one file past what a `u16` file id can address, and text whose byte offsets
//! are not its columns.

use std::fs;
use std::path::{Path, PathBuf};

use flat_store::{check, codec, fidelity_json_quote, measure_audited, Finding};

fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "flat-store-roundtrip-{}-{name}-{}",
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

fn clean(name: &str, files: &[(&str, &str)]) -> Finding {
    let root = tree(name, files);
    let finding = check(&root).unwrap_or_else(|err| panic!("{name}: ingest refused: {err}"));
    assert!(finding.source_diff.differing == 0, "{name}: {:?}", finding.source_diff.lines);
    assert!(finding.store_diff.differing == 0, "{name}: {:?}", finding.store_diff.lines);
    assert_eq!(finding.utf8_boundary_failures, 0, "{name}: char boundaries");
    assert_eq!(finding.dangling_owners, 0, "{name}: dangling owners");
    assert_eq!(finding.table_partition_failures, 0, "{name}: body tables");
    assert_eq!(finding.reintern_failures, 0, "{name}: index rebuild");
    assert_eq!(finding.item_span_mismatches, 0, "{name}: item extents");
    assert!(finding.ok(), "{name}: not ok");
    let _ = fs::remove_dir_all(&root);
    finding
}

const LIB: &str = r#"//! a crate with items, bodies, predicates and strings
pub mod inner;

use inner::Thing;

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

pub fn empty() {}

pub fn helper(v: u64) -> u64 {
    let s = v + 1;
    match s {
        0 => 1,
        n => n * 2,
    }
}
"#;

const INNER: &str = r#"pub struct Thing {
    pub a: u8,
}

pub fn make() -> Thing {
    Thing { a: 1 }
}
"#;

#[test]
fn a_crate_round_trips_with_an_empty_diff() {
    let finding = clean("crate", &[("src/lib.rs", LIB), ("src/inner.rs", INNER)]);
    assert!(finding.files == 2, "files: {}", finding.files);
    assert_eq!(finding.defs as u64, finding.items, "every item is one def");
    assert_eq!(finding.hir as u64, finding.nodes, "every node is one row");
    assert!(finding.hir > 0 && finding.bodies > 0);
    assert_eq!(finding.store_sha256, finding.decode_sha256);
    assert!(finding.encoded_bytes > 0);
}

#[test]
fn a_body_with_no_statements_keeps_its_span() {
    // `empty` has one scope and no statements. Its extent used to live only on
    // its statement rows, so it had none.
    let root = tree(
        "empty-body",
        &[(
            "src/lib.rs",
            "pub fn nothing() {}\n\npub fn also_nothing() { }\n",
        )],
    );
    let finding = check(&root).unwrap();
    assert_eq!(finding.bodies, 2);
    assert_eq!(finding.source_diff.differing, 0);
    assert_eq!(finding.stmts, 0);
    assert!(finding.ok());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn two_files_that_share_a_module_do_not_share_a_definition() {
    // `src/lib.rs` and `src/main.rs` both resolve to module "" in the ingest's
    // path scheme, and both start with a `use`: without the file in the path
    // hash they collide and one definition disappears.
    let use_line = "use std::fmt;\n";
    let finding = clean(
        "same-module",
        &[
            ("src/lib.rs", use_line),
            ("src/main.rs", use_line),
        ],
    );
    assert_eq!(finding.defs as u64, finding.items);
    assert_eq!(finding.defs, 2);
}

#[test]
fn a_span_wider_than_the_packed_u16_is_clamped_and_counted() {
    let blob = "a".repeat(70_000);
    let text = format!("pub const BLOB: &str = \"{blob}\";\n");
    let root = tree("wide", &[("src/lib.rs", &text)]);
    let finding = check(&root).unwrap();
    assert_eq!(finding.span_width_clamped, 1, "one row is wider than u16");
    assert_eq!(finding.widest_span_read, 70_002);
    assert_eq!(finding.widest_span_stored, 65_535);
    assert_eq!(
        finding.source_diff.differing, 1,
        "the clamp is a diff, not a silence"
    );
    assert!(finding
        .clamped_span_examples
        .iter()
        .any(|line| line.contains("tail_bytes_lost=4467")));
    assert_eq!(finding.store_diff.differing, 0, "the clamp survives decode");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_clamp_inside_three_byte_text_does_not_land_on_a_char_boundary() {
    let blob = "\u{65e5}".repeat(24_000);
    let text = format!("pub const BLOB: &str = \"{blob}\";\n");
    let root = tree("wide-utf8", &[("src/lib.rs", &text)]);
    let finding = check(&root).unwrap();
    assert_eq!(finding.span_width_clamped, 1);
    assert_eq!(finding.widest_span_read, 72_002);
    assert_eq!(
        finding.utf8_boundary_failures, 1,
        "a u16 cut can split a character"
    );
    assert!(!finding.ok(), "a split char is a loss, not a pass");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn multi_byte_text_round_trips_on_byte_offsets() {
    let text = "//! caf\u{e9} \u{65e5}\u{672c}\u{8a9e} \u{1f980}\n\
                pub fn jalape\u{f1}o(caf\u{e9}: u32) -> u32 {\n    \
                let r\u{e9}sum\u{e9} = caf\u{e9} + 1;\n    r\u{e9}sum\u{e9}\n}\n\
                pub const GRUSS: &str = \"Gr\u{fc}\u{df}e \u{65e5}\u{672c}\";\n";
    let finding = clean("utf8", &[("src/lib.rs", text)]);
    assert!(finding.hir > 10);
    assert_eq!(finding.utf8_boundary_failures, 0);
}

#[test]
fn the_file_bound_refuses_one_past_a_u16_and_accepts_the_last() {
    let root = tree("many-files", &[("src/seed.rs", "pub fn seed() {}\n")]);
    let src = root.join("src");
    // The seed plus this many is 65,536: one past what a u16 file id addresses.
    for index in 0..u16::MAX as u32 {
        fs::write(src.join(format!("m{index:05}.rs")), format!("pub fn f{index}() {{}}\n"))
            .unwrap();
    }
    let refused = check(&root).expect_err("65,536 files must be refused");
    assert!(refused.contains("65536 files"), "{refused}");
    assert!(refused.contains("at most 65535"), "{refused}");

    fs::remove_file(src.join(format!("m{:05}.rs", u16::MAX - 1))).unwrap();
    let finding = check(&root).unwrap();
    assert_eq!(finding.files, u16::MAX as u64, "65,535 files is the last tree");
    assert_eq!(finding.source_diff.differing, 0);
    assert_eq!(finding.store_diff.differing, 0);
    assert_eq!(finding.dangling_owners, 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_image_is_deterministic_and_a_bad_one_is_refused() {
    let root = tree("codec", &[("src/lib.rs", LIB)]);
    let (store, _report, _audit) = measure_audited(&root).unwrap();
    let first = codec::encode(&store);
    let second = codec::encode(&store);
    assert_eq!(first, second, "the same store encodes to the same bytes");

    let decoded = codec::decode(&first).unwrap();
    assert_eq!(codec::encode(&decoded), first, "decode then encode is a fixed point");

    let mut magic = first.clone();
    magic[0] = b'X';
    assert!(codec::decode(&magic).is_err());

    let mut trailing = first.clone();
    trailing.push(0);
    assert!(codec::decode(&trailing).is_err());

    assert!(codec::decode(&first[..first.len() / 2]).is_err());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_json_quote_keeps_a_path_outside_ascii() {
    let mut out = String::new();
    fidelity_json_quote(&mut out, "/tmp/caf\u{e9}/\"x\"");
    assert_eq!(out, "\"/tmp/caf\u{e9}/\\\"x\\\"\"");
    let _ = Path::new(".");
}
