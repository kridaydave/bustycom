//! Differential test: the zero-`syn` body parser and the `syn` front end must
//! build the *same* `BodyTree` for every function body in the conformance corpus.
//!
//! For each `.rs` file under `conformance/corpus/`, this test:
//!
//! 1. parses the whole file with [`busty_syntax::reference_bodies`], getting the
//!    `syn` front end's [`BodyTree`](busty_syntax::BodyTree) for every function
//!    body and the body's `[lo, hi)` byte range in the file;
//! 2. slices those exact bytes and parses them again with
//!    [`busty_syntax::fast::parse_body`];
//! 3. asserts the two trees are structurally equal — every node, every field, and
//!    every `Span`.
//!
//! The exactness bar comes from the conformance scoreboard:
//!
//! * a body whose corpus **case passed** (its program compiles and runs the same
//!   as `rustc`) must match the `syn` tree byte for byte, span for span;
//! * a body whose case was **refused** may differ only in the free-text message of
//!   an `Unsupported` node — those strings are `quote!`-rendered from `syn` types
//!   the zero-`syn` parser deliberately cannot rebuild, so the refusal *shape* is
//!   compared (both sides refuse the same construct) while the wording is not.
//!
//! Any body that parses differently fails the test and prints both trees.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use busty_span::FileId;
use busty_syntax::fast;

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

/// The corpus case paths the scoreboard records as **passed** (as repository-
/// relative strings like `conformance/corpus/arrays/array_repeat.rs`).
fn passed_cases(root: &Path) -> HashSet<String> {
    let Ok(text) = std::fs::read_to_string(root.join("conformance/scoreboard.json")) else { return HashSet::new() };
    let mut out = HashSet::new();
    // A tiny, tolerant scan for `"case": "<path>"` … `"verdict": "passed"` pairs.
    let mut current_case: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("\"case\":") {
            if let Some(value) = json_string(rest) {
                current_case = Some(value);
            }
        } else if let Some(rest) = line.strip_prefix("\"verdict\":") {
            if json_string(rest).as_deref() == Some("passed") {
                if let Some(case) = current_case.take() {
                    out.insert(case);
                }
            }
        }
    }
    out
}

/// The first JSON string literal in `text` (`"..."`), if any.
fn json_string(text: &str) -> Option<String> {
    let start = text.find('"')? + 1;
    let mut out = String::new();
    let mut chars = text[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            other => out.push(other),
        }
    }
    None
}

fn corpus_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_rs(&root.join("conformance/corpus"), &mut files);
    files.sort();
    files
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Whether a corpus file belongs to a passing case: either the file itself is a
/// passed single-file case, or it lives inside a passed directory case.
fn is_passing(rel: &str, passed: &HashSet<String>) -> bool {
    if passed.contains(rel) {
        return true;
    }
    passed.iter().any(|case| !case.ends_with(".rs") && rel.starts_with(&format!("{case}/")))
}

/// A structural fingerprint — the tree's `Debug` form with two erasures that keep
/// it an honest structural comparison:
///
/// * a `MacroExpr`'s `tokens` (a `proc_macro2::TokenStream` the zero-`syn` parser
///   is built not to construct; its parsed arguments are compared instead);
/// * when `loose`, the free-text payload of an `Unsupported(…)` node (the
///   `quote!`-rendered message, exempted for refused cases).
fn fingerprint(tree: &busty_syntax::BodyTree, loose: bool) -> String {
    let raw = format!("{tree:#?}");
    let mut out = String::with_capacity(raw.len());
    let mut lines = raw.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("tokens: TokenStream") {
            let mut depth = bracket_delta(line);
            while depth > 0 {
                match lines.next() {
                    Some(next) => depth += bracket_delta(next),
                    None => break,
                }
            }
            out.push_str("<tokens erased>\n");
            continue;
        }
        if trimmed.starts_with("tokens: Some(") {
            let mut depth = paren_delta(line);
            while depth > 0 {
                match lines.next() {
                    Some(next) => depth += paren_delta(next),
                    None => break,
                }
            }
            out.push_str("<tokens erased>\n");
            continue;
        }
        // The `arguments_error` free text is also `syn`-rendered prose (a parse
        // error message); keep its Some/None presence but not its wording.
        if let Some(pos) = trimmed.find("arguments_error: Some(") {
            out.push_str(&line[..line.len() - trimmed.len() + pos]);
            out.push_str("arguments_error: Some(<msg>)\n");
            let mut depth = paren_delta(&line[pos..]);
            while depth > 0 {
                match lines.next() {
                    Some(next) => depth += paren_delta(next),
                    None => break,
                }
            }
            continue;
        }
        // A `PatTree::Unsupported { what: … }` carries the same kind of
        // `quote!`-rendered prose as `Unsupported(…)`; in loose mode keep the shape
        // but not the wording.
        if loose && trimmed.starts_with("what: ") {
            let indent = &line[..line.len() - trimmed.len()];
            out.push_str(&format!("{indent}what: <msg>\n"));
            continue;
        }
        if loose && trimmed.contains("Unsupported(") {
            // Skip the message lines until the matching close paren.
            let mut depth = paren_delta(line);
            while depth > 0 {
                match lines.next() {
                    Some(next) => depth += paren_delta(next),
                    None => break,
                }
            }
            out.push_str("Unsupported(<msg>)\n");
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn bracket_delta(line: &str) -> i32 {
    line.bytes().filter(|b| *b == b'[').count() as i32 - line.bytes().filter(|b| *b == b']').count() as i32
}

fn paren_delta(line: &str) -> i32 {
    line.bytes().filter(|b| *b == b'(').count() as i32 - line.bytes().filter(|b| *b == b')').count() as i32
}

#[test]
fn every_corpus_body_parses_the_same_both_ways() {
    let root = repo_root().expect("find the repository root");
    let passed = passed_cases(&root);
    assert!(!passed.is_empty(), "the scoreboard has no passed cases; is it where expected?");
    let files = corpus_files(&root);
    assert!(!files.is_empty(), "found no corpus files under conformance/corpus");

    let mut bodies = 0usize;
    let mut matched = 0usize;
    let mut declined = 0usize;
    let mut passing_bodies = 0usize;
    let mut failures: Vec<(String, String)> = Vec::new();
    let mut gaps: Vec<(String, String)> = Vec::new();

    for path in &files {
        let Ok(src) = std::fs::read_to_string(path) else { continue };
        let rel = path.strip_prefix(&root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        let loose = !is_passing(&rel, &passed);
        let reference = busty_syntax::reference_bodies(FileId(0), &src);
        for (lo, hi, expected) in reference {
            bodies += 1;
            if !loose {
                passing_bodies += 1;
            }
            let slice = &src[lo as usize..hi as usize];
            match fast::parse_body(slice, FileId(0), lo) {
                Ok(fast_tree) => {
                    let want = fingerprint(&expected, loose);
                    let got = fingerprint(&fast_tree, loose);
                    if want == got {
                        matched += 1;
                    } else {
                        failures.push((format!("{rel} @ {lo}"), first_diff(&want, &got)));
                    }
                }
                Err(refusal) => {
                    // The zero-`syn` parser hands a body it cannot judge back to the
                    // `syn` front end rather than building a node whose message it would
                    // have to write — the attribute refusal names what the source wrote,
                    // and one front end names it. So a refusal is a gap only where the
                    // reference tree is not itself a refusal: on a case that must
                    // compile any refusal is a defect, and on one that must not, both
                    // trees have to decline the same body.
                    let reference_declines = fingerprint(&expected, true).contains("Unsupported(<msg>)");
                    if loose && reference_declines {
                        declined += 1;
                    } else {
                        gaps.push((format!("{rel} @ {lo}"), refusal.message));
                    }
                }
            }
        }
    }

    eprintln!(
        "fast body diff: {bodies} bodies ({passing_bodies} in passing cases), {matched} matched, {declined} declined by both trees, {} mismatched, {} refused",
        failures.len(),
        gaps.len()
    );

    if !failures.is_empty() || !gaps.is_empty() {
        let mut report = String::new();
        if !failures.is_empty() {
            report.push_str("structural mismatches:\n");
            for (where_, detail) in failures.iter().take(40) {
                report.push_str(&format!("  {where_}:\n{detail}\n"));
            }
        }
        if !gaps.is_empty() {
            report.push_str("bodies the fast parser refused:\n");
            for (where_, message) in gaps.iter().take(40) {
                report.push_str(&format!("  {where_}: {message}\n"));
            }
        }
        panic!("{report}");
    }
    assert_eq!(matched + declined, bodies, "every corpus body must match, or be declined by both trees");
}

/// The first line where two structured `Debug` fingerprints differ, with context.
fn first_diff(want: &str, got: &str) -> String {
    let want_lines: Vec<&str> = want.lines().collect();
    let got_lines: Vec<&str> = got.lines().collect();
    let mut out = String::new();
    let n = want_lines.len().max(got_lines.len());
    for i in 0..n {
        let w = want_lines.get(i).copied().unwrap_or("<missing>");
        let g = got_lines.get(i).copied().unwrap_or("<missing>");
        if w != g {
            for j in i.saturating_sub(3)..i {
                out.push_str(&format!("    want| {}\n", want_lines.get(j).copied().unwrap_or("")));
                out.push_str(&format!("    got | {}\n", got_lines.get(j).copied().unwrap_or("")));
            }
            out.push_str(&format!("  > want| {w}\n"));
            out.push_str(&format!("  > got | {g}\n"));
            break;
        }
    }
    out
}
