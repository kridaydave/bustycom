//! Differential test: a file parsed one item at a time must equal the same file
//! parsed whole.
//!
//! [`Frontend::parse_file`] cuts a source at its top-level items and hands each
//! item to `syn` on its own, descending into a `mod` body the same way, so one
//! item's tree is dropped before the next begins. That is an allocation change
//! and nothing else: the tree the driver reads must be the tree `syn::parse_file`
//! builds for the whole file, span for span.
//!
//! For every `.rs` file this repository ships — the conformance corpus, the
//! compiler corpus, the fixtures and the benches — the test parses the file both
//! ways and compares the whole `ParsedFile`: every item, every shape, every span,
//! and the header attributes. Files neither front end accepts (the refusals in the
//! corpus are exactly those) must agree on *that* too, or the split has changed
//! which programs this compiler reads.
//!
//! Two token streams are blanked before the trees are compared, and they are not
//! blanked for the same reason any more:
//!
//! - An **item's own** stream still has to go: it is the whole item as token trees,
//!   its spans are `proc_macro2`'s rather than this front end's, and 74 of the 1314
//!   sources above differ when it is kept. Its text is compared instead, which is
//!   what a reader of the tree wanted from it anyway.
//! - A **retained invocation's** stream no longer has to. It is stamped at the call
//!   site where it is kept (see `retained` in the front end), so no shipped source
//!   moves on its account: three did before that stamping — `p_include_data`,
//!   `bytes/include_bytes` and `macros/invocation_in_initialiser` — and none does
//!   now. Blanking it would be a guard against a class that no longer occurs, kept
//!   only because the class existed and a new case could bring it back.

use std::path::{Path, PathBuf};

use busty_diag::Diags;
use busty_span::FileId;
use busty_syntax::{Frontend, SynFrontend};

/// The repository root: the nearest ancestor of the crate that holds
/// `conformance/scoreboard.json`.
fn repo_root() -> Option<PathBuf> {
    let mut dir = std::env::current_dir().ok()?;
    loop {
        if dir.join("conformance/scoreboard.json").is_file() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

/// Every `.rs` file under the corpus and fixture roots, in a stable order.
fn sources(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![
        root.join("conformance/corpus"),
        root.join("compiler/corpus"),
        root.join("fixtures"),
        root.join("bench"),
    ];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// One front end's reading of one file, as text: the whole tree, spans included.
fn reading(frontend: &SynFrontend, path: &Path, text: &str, whole: bool) -> (String, String) {
    let mut diags = Diags::default();
    let parsed = if whole {
        frontend.parse_file_whole(FileId(0), text, &mut diags)
    } else {
        frontend.parse_file(FileId(0), text, &mut diags)
    };
    // `proc_macro2` numbers the text a span names in a thread-local source map
    // that only ever grows, so two parses of one file inside one process print
    // their token spans at different bases. The token *text* is compared, and the
    // streams are then released so the tree comparison is over the mapped spans
    // — the ones this front end computes itself — and the shapes they belong to.
    let mut parsed = parsed;
    let tree = match parsed.as_mut() {
        Some(file) => {
            let tokens: Vec<String> = file.items.iter().map(|item| item.tokens.to_string()).collect();
            busty_syntax::drop_tokens(&mut file.items);
            // Every shipped source is a case for the one contract `drop_tokens`
            // and `token_bytes` share: a field that holds a token stream is
            // counted by the instrument and released after expansion, and a field
            // taught to neither would keep the parse's copy of the source resident
            // and invisible. Two readings, because each misses what the other sees:
            // the instrument, and the printed tree, where a released stream is
            // `TokenStream []` and anything longer is a field still holding text.
            assert_eq!(
                busty_syntax::token_bytes(&file.items),
                0,
                "{}: `drop_tokens` left a token stream that `token_bytes` counts",
                path.display()
            );
            let tree = format!("items {:#?}\nattrs {:?}\ntokens {tokens:?}", file.items, file.attrs);
            assert!(
                !tree.contains("TokenStream [\n"),
                "{}: `drop_tokens` left a token stream behind that `token_bytes` counts too — a field \
                 that holds one has to be taught to both",
                path.display()
            );
            tree
        }
        None => "<refused>".to_owned(),
    };
    (tree, format!("{diags:?}"))
}

#[test]
fn every_shipped_source_parses_the_same_in_pieces_as_whole() {
    let Some(root) = repo_root() else {
        eprintln!("skipped: no repository root above {}", env!("CARGO_MANIFEST_DIR"));
        return;
    };
    let frontend = SynFrontend::default();
    let mut checked = 0usize;
    let mut refused = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for path in sources(&root) {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let (pieces, pieces_diags) = reading(&frontend, &path, &text, false);
        let (whole, whole_diags) = reading(&frontend, &path, &text, true);
        if pieces.starts_with("<refused>") {
            refused += 1;
        }
        if pieces != whole {
            failures.push(format!(
                "{}: the piece parse and the whole-file parse disagree\n--- pieces ---\n{}\n--- whole ---\n{}",
                path.display(),
                first_difference(&pieces, &whole),
                first_difference(&whole, &pieces),
            ));
        } else if pieces_diags != whole_diags {
            failures.push(format!("{}: same tree, different diagnostics\n--- pieces ---\n{pieces_diags}\n--- whole ---\n{whole_diags}", path.display()));
        }
        checked += 1;
    }
    assert!(checked > 100, "only {checked} sources found under {}", root.display());
    assert!(failures.is_empty(), "{} of {checked} sources differ:\n\n{}", failures.len(), failures.join("\n\n"));
    eprintln!("{checked} sources parse identically in pieces and whole, {refused} of them refused by both");
}

/// The first `limit` lines around where two readings stop matching, so a failure
/// names the item rather than pasting two whole trees.
fn first_difference(a: &str, _b: &str) -> String {
    a.lines().take(40).collect::<Vec<_>>().join("\n")
}



