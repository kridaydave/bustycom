//! The doc-test stage of `cargo test`, served by this compiler.
//!
//! `cargo test` runs doc tests by spawning `rustdoc --test <root>.rs
//! --test-run-directory <dir> --extern dep=<libdep-<hash>>.rlib`, and rustdoc is
//! rustc: it decodes that dependency's `.rmeta` with rustc's own encoder. This
//! compiler writes `BUSTYMETA3` (`busty-meta`), so the toolchain's rustdoc stops
//! with
//!
//! ```text
//! E0786: found invalid metadata files for crate `dep`
//! ```
//!
//! while the unit-test stage — which never reads a dependency's image — is fine.
//! That is the whole failure: the doc-test stage is the part of `cargo test` that
//! needs rustc's metadata format, and no amount of codegen compatibility reaches
//! it. Teaching rustc's encoder is a different, much larger job; who serves the
//! stage is the small one.
//!
//! So `bustc` serves it, and `RUSTDOC` names the compiler that already built the
//! crate:
//!
//! ```text
//! RUSTC=<abs>/bustc RUSTDOC=<abs>/bustc cargo test
//! ```
//!
//! One binary, so the doc-test rules have one implementation and every snippet is
//! compiled by this compiler against this compiler's images — which is what a doc
//! test is for: a snippet sees what a dependent crate sees.
//!
//! # How an invocation is recognised
//!
//! `--test` alone is rustc's own harness build (`bustc --test src/lib.rs` builds
//! and runs the crate's unit tests), so rustdoc mode is *not* `--test`:
//!
//! - the program name contains `rustdoc` (a `rustdoc` symlink to `bustc`), or
//! - the line carries a flag rustc does not have: `--test-run-directory` and
//!   `--persist-doctests`, which cargo passes on every `cargo test` doc stage, and
//!   the `--crate-version`, `--markdown-*` and `--html-*` flags of a documentation
//!   build.
//!
//! Anything that is not `--test` (`cargo doc`) is refused by name rather than
//! answered with nothing: an invocation that renders no documentation and exits 0
//! is the silent pass this stage exists to remove.
//!
//! # Fence words
//!
//! Fence words are rustdoc's, measured word by word against rustdoc 1.99:
//! `rust` (case-sensitive) and the bare fence are Rust; `no_run` compiles only;
//! `ignore` is reported and not run, and `ignore-<target>` only when the host
//! triple contains the target; `should_panic` and `should_panic(expected = "..")`
//! expect a panic and the message is not checked; `compile_fail` and
//! `compile_fail,<code>` expect a compile error and the code is not checked;
//! `test_harness` builds the snippet with `--test`; `standalone_crate` changes
//! nothing here; `edition2015|2018|2021|2024` picks the edition; `playground` and
//! `only-<target>` are no-ops the way they are to rustdoc. A fence that is Rust
//! and carries a word nobody knows still runs, and the word is reported as a
//! warning — a Rust fence is never dropped. A fence whose first word is not Rust
//! is a foreign-language block and is skipped: `text,no_run` is skipped and
//! `rust,not_an_attribute` runs. `# ` lines are compiled and not reported, and
//! `##` is a literal `#`.
//!
//! Both of rustdoc's spellings are read — `///` / `//!` line comments and `/** */` /
//! `/*! */` block comments, whose `*` gutter rustdoc strips — because a document
//! this stage cannot see is one it would answer `ok` about over an empty set.
//! Module files declared with `mod x;` (and `#[path = ".."] mod x;`) are followed
//! from the root. A snippet is wrapped in `fn main` unless it declares one, and the
//! search for that declaration skips comments and string literals, so prose that
//! mentions `fn main` does not put the snippet's statements at item level.
//!
//! A snippet's leading `#![…]` lines are hoisted above the program rustdoc
//! generates, as rustdoc hoists them: they are the *crate's* attributes, so
//! `#![allow(unused_variables)]` at the top of a fence applies to the wrapper and
//! `#![no_std]` makes the doctest crate `no_std`. The run of them ends at the first
//! line that is not blank and not `#![…]` — an inner attribute after a statement is
//! `error: an inner attribute is not permitted in this context` to rustc, and this
//! stage leaves it where it was written so the compiler refuses it there.
//!
//! What it does not collect, stated because a doc test that silently does not run is
//! worse than one that fails: doc tests reached through `include!`, `#[doc =
//! include_str!(..)]`, or a macro's expansion.
//!
//! A flag on the line that this stage does not understand is refused (exit 2, no
//! verdict) rather than dropped: `--cfg` and a lint level can change what a snippet
//! compiles to, and a verdict about a differently-built program is not a weaker
//! check.`

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::cli::HOST;
use crate::Status;

/// Words that make a fence Rust when one of them is its first word.
const RUST_ATTRIBUTES: [&str; 4] = ["no_run", "ignore", "compile_fail", "test_harness"];
/// HTML-only words: rustdoc runs the fence under them.
const HARMLESS: [&str; 2] = ["playground", "noplayground"];
/// `standalone_crate` is what every snippet here already is.
const STANDALONE: &str = "standalone_crate";

/// A stage that cannot run at all, distinct from a doc test that failed — exit 2 is
/// "bad input, nothing was measured" rather than a verdict about any program.
const CANNOT_RUN: Status = Status::Unusable;

/// Whether this invocation is `cargo test`'s doc stage.
///
/// `argv` is what `run` was handed, i.e. without the program name, which is read
/// from the process so a `rustdoc` symlink is honoured.
pub fn invoked_as_rustdoc(argv: &[OsString]) -> bool {
    if named_rustdoc() {
        return true;
    }
    argv.iter().any(|arg| is_rustdoc_only_flag(&arg.to_string_lossy()))
}

fn named_rustdoc() -> bool {
    std::env::args_os()
        .next()
        .and_then(|arg| Path::new(&arg).file_name().map(|name| name.to_string_lossy().to_ascii_lowercase()))
        .is_some_and(|name| name.contains("rustdoc"))
}

/// The flags rustc does not have. With `--test` they are what makes a line a
/// doc-test line rather than a harness build; without it they are what makes it a
/// documentation build, which this stage refuses by name instead of compiling the
/// crate as if the line had asked for a library.
fn is_rustdoc_only_flag(arg: &str) -> bool {
    const RUSTDOC_ONLY: [&str; 18] = [
        "--test-run-directory",
        "--persist-doctests",
        "--crate-version",
        "--markdown-css",
        "--markdown-playground-url",
        "--markdown-before-content",
        "--markdown-after-content",
        "--html-before-content",
        "--html-after-content",
        "--html-in-header",
        "--output-format",
        "--document-private-items",
        "--document-hidden-items",
        "--enable-index-page",
        "--index-page",
        "--resource-suffix",
        "--show-type-layout",
        "--extern-html-root-url",
    ];
    RUSTDOC_ONLY.iter().any(|flag| arg == *flag || arg.starts_with(&format!("{flag}=")))
}

/// Run one rustdoc-shaped invocation. `Status` is rustdoc's: 0 when every snippet
/// behaved, 1 when one did not (cargo's own doc-test verdict), 2 when the stage
/// cannot run — a shape it does not serve, or a line with no source root.
pub fn run(argv: &[OsString]) -> Status {
    if !argv.iter().any(|arg| arg == "--test") {
        eprintln!(
            "error: bustc does not render documentation, only the doc-test stage of `cargo test`. \
             This invocation asked for something else (`cargo doc` builds HTML), so it is refused \
             instead of answered with nothing. Point `RUSTDOC` at the toolchain's rustdoc for it; \
             the doc tests it stages then stop at E0786, which is why `RUSTDOC=bustc` exists."
        );
        return CANNOT_RUN;
    }
    let flags = match Flags::parse(argv) {
        Ok(flags) => flags,
        Err(message) => {
            eprintln!("error: {message}");
            return CANNOT_RUN;
        }
    };
    let Some(work) = Work::create() else {
        eprintln!("error: bustc could not create a scratch directory for the doc tests");
        return CANNOT_RUN;
    };

    let started = Instant::now();
    let host = flags.target.clone().unwrap_or_else(|| HOST.to_owned());
    let mut rows: Vec<Row> = Vec::new();
    let mut index = 0;
    for path in module_files(&flags.source) {
        let display = display_path(&path);
        for snippet in snippets(&path, &display, &host) {
            index += 1;
            for word in &snippet.warnings {
                eprintln!(
                    "warning: {}: unknown fence attribute `{word}`, which rustdoc ignores too; the test runs anyway",
                    snippet.label
                );
            }
            let verdict = if snippet.attributes.ignore {
                Verdict::Ignored
            } else {
                judge(&work.dir, &snippet, &flags, index)
            };
            rows.push(Row { label: snippet.label, verdict });
        }
    }

    report(&rows, started);
    if rows.iter().any(|row| matches!(row.verdict, Verdict::Failed(_))) {
        Status::Failure
    } else {
        Status::Success
    }
}

/// One snippet's verdict: compile it, then run it unless its tag says otherwise.
fn judge(work: &Path, snippet: &Snippet, flags: &Flags, index: usize) -> Verdict {
    let compiled = compile(work, snippet, flags, index);
    if snippet.attributes.compile_fail {
        // A snippet tagged `compile_fail` passes when the compiler refuses it: a
        // stage that cannot see a refusal reports the opposite.
        return match compiled {
            None => Verdict::Ok,
            Some(_) => Verdict::Failed("expected the snippet to fail to compile, but it compiled\n".to_owned()),
        };
    }
    let Some(binary) = compiled else {
        return Verdict::Failed(diagnostics(work, index));
    };
    if snippet.attributes.no_run {
        return Verdict::Ok;
    }
    run_snippet(&binary, flags, snippet)
}

fn run_snippet(binary: &Path, flags: &Flags, snippet: &Snippet) -> Verdict {
    let directory = flags
        .run_dir
        .clone()
        .or_else(|| binary.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let output = match Command::new(binary).args(&flags.harness_args).current_dir(directory).output() {
        Ok(output) => output,
        Err(error) => return Verdict::Failed(format!("the snippet could not be run: {error}\n")),
    };
    // `should_panic(expected = "..")` accepts the form and does not check the
    // message, which is rustdoc's own rule.
    let ok = if snippet.attributes.should_panic {
        !output.status.success()
    } else {
        output.status.success()
    };
    if ok {
        return Verdict::Ok;
    }
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Verdict::Failed(text)
}

struct Row {
    label: String,
    verdict: Verdict,
}

enum Verdict {
    Ok,
    Ignored,
    Failed(String),
}

fn report(rows: &[Row], started: Instant) {
    println!("\nrunning {} tests", rows.len());
    for row in rows {
        let verdict = match row.verdict {
            Verdict::Ok => "ok",
            Verdict::Ignored => "ignored",
            Verdict::Failed(_) => "FAILED",
        };
        println!("test {} ... {verdict}", row.label);
    }
    let failures: Vec<&Row> = rows.iter().filter(|row| matches!(row.verdict, Verdict::Failed(_))).collect();
    if !failures.is_empty() {
        println!("\nfailures:\n");
        for row in &failures {
            if let Verdict::Failed(reason) = &row.verdict {
                println!("---- {} stdout ----", row.label);
                println!("{}", reason.trim_end());
                println!();
            }
        }
    }
    let ignored = rows.iter().filter(|row| matches!(row.verdict, Verdict::Ignored)).count();
    let failed = failures.len();
    println!(
        "\ntest result: {}. {} passed; {} failed; {} ignored; 0 measured; 0 filtered out; finished in {:.2}s\n",
        if failed == 0 { "ok" } else { "FAILED" },
        rows.len() - failed - ignored,
        failed,
        ignored,
        started.elapsed().as_secs_f64()
    );
}

// ---------------------------------------------------------------------------
// What a `rustdoc --test` line says
// ---------------------------------------------------------------------------

struct Flags {
    source: PathBuf,
    edition: String,
    run_dir: Option<PathBuf>,
    externs: Vec<String>,
    libraries: Vec<String>,
    target: Option<String>,
    /// `--test-args`: what cargo forwards from `cargo test --quiet` and friends.
    /// rustdoc hands these to each snippet it runs, so they are handed on too —
    /// dropping them would change what a `test_harness` snippet prints.
    harness_args: Vec<String>,
    /// `--cfg`: what cargo derived from the crate's features. rustdoc hands each
    /// one to the snippet it compiles, and so does this — a fence built without
    /// the crate's cfg set is a fence about a different program, which is why a
    /// `--cfg` this stage cannot act on is refused rather than dropped.
    cfgs: Vec<String>,
}

impl Flags {
    /// The flags this stage reads. A flag it understands and does not need is
    /// dropped; a flag it does not understand is refused, because a flag that can
    /// change what a snippet means (`--cfg`, a lint level) silently ignored is a
    /// verdict about a program the user asked to be built differently.
    fn parse(argv: &[OsString]) -> Result<Flags, String> {
        let mut source: Option<PathBuf> = None;
        let mut edition = "2015".to_owned();
        let mut run_dir = None;
        let mut target = None;
        let mut externs = Vec::new();
        let mut libraries = Vec::new();
        let mut harness_args = Vec::new();
        let mut cfgs = Vec::new();

        let mut unrecognised: Vec<String> = Vec::new();
        let mut index = 0;
        while index < argv.len() {
            let arg = argv[index].to_string_lossy().into_owned();
            index += 1;
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) if arg.starts_with("--") => (name.to_owned(), Some(value.to_owned())),
                _ => (arg.clone(), None),
            };
            if let Some(inline) = inline {
                if !understood(&name) {
                    unrecognised.push(name.clone());
                }
                match name.as_str() {
                    "--edition" => edition = inline,
                    "--test-run-directory" => run_dir = Some(PathBuf::from(inline)),
                    "--target" => target = Some(inline),
                    "--extern" => externs.push(inline),
                    "--test-args" => harness_args.extend(inline.split(',').map(str::to_owned)),
                    "--cfg" => cfgs.push(inline),
                    _ => {}
                }
                continue;
            }
            if name == "-L" || arg.starts_with("-L") {
                let value = if arg.len() > 2 {
                    Some(arg[2..].to_owned())
                } else if index < argv.len() {
                    index += 1;
                    Some(argv[index - 1].to_string_lossy().into_owned())
                } else {
                    None
                };
                if let Some(value) = value {
                    libraries.push(value);
                }
                continue;
            }
            if is_value_flag(&name) {
                if !understood(&name) {
                    unrecognised.push(name.clone());
                }
                let Some(value) = argv.get(index).map(|value| value.to_string_lossy().into_owned()) else {
                    continue;
                };
                index += 1;
                match name.as_str() {
                    "--edition" => edition = value,
                    "--test-run-directory" => run_dir = Some(PathBuf::from(value)),
                    "--target" => target = Some(value),
                    "--extern" => externs.push(value),
                    "--test-args" => harness_args.extend(value.split(',').map(str::to_owned)),
                    "--cfg" => cfgs.push(value),
                    _ => {}
                }
                continue;
            }
            if !arg.starts_with('-') && source.is_none() && arg.ends_with(".rs") {
                source = Some(PathBuf::from(&arg));
            } else if arg.starts_with('-') && !understood(&name) {
                unrecognised.push(name.clone());
            }
        }
        if let Some(flag) = unrecognised.first() {
            return Err(format!(
                "`{flag}` is not a flag this doc-test stage understands. It is refused rather than \
                 ignored: a flag that can change what a snippet means has to take effect or be \
                 named. The stage reads --edition, --test-run-directory, --extern, -L and --target, \
                 and passes over rustdoc's own rendering flags and cargo's -C/--check-cfg/--color/\
                 --error-format/--json."
            ));
        }

        let source = source.ok_or_else(|| {
            format!(
                "no source root in `{}`: a doc-test line names the crate root to read",
                argv.iter().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>().join(" ")
            )
        })?;
        if !source.is_file() {
            return Err(format!("the crate root `{}` is not a file", source.display()));
        }
        Ok(Flags { source, edition, run_dir, externs, libraries, target, harness_args, cfgs })
    }
}

/// The flags a doc-test line may carry. Those the stage reads are in [`Flags::parse`];
/// the rest are the ones that cannot change a snippet's meaning — rustdoc's rendering
/// flags (a snippet is compiled, not rendered) and cargo's codegen bookkeeping.
fn understood(name: &str) -> bool {
    const UNDERSTOOD: [&str; 26] = [
        "--test",
        "--edition",
        "--test-run-directory",
        "--extern",
        "-L",
        "--target",
        "--crate-name",
        "--crate-type",
        "--color",
        "--error-format",
        "--json",
        "--check-cfg",
        "--cap-lints",
        "--test-args",
        "--cfg",
        "--out-dir",
        "-o",
        "--crate-version",
        "--document-private-items",
        "--document-hidden-items",
        "--output-format",
        "--persist-doctests",
        "--enable-index-page",
        "--index-page",
        "--resource-suffix",
        "--show-type-layout",
    ];
    UNDERSTOOD.contains(&name)
        || name.starts_with("-C")
        || name.starts_with("-L")
        // Nightly cargo adds this to lines that use a nightly rustdoc; it says
        // nothing about a snippet.
        || name == "-Zunstable-options"
        || name.starts_with("--markdown-")
        || name.starts_with("--html-")
}

/// Flags whose value is the next argument. Without this the value of `-C` or
/// `--color` could be mistaken for the crate root.
fn is_value_flag(name: &str) -> bool {
    matches!(
        name,
        "-C" | "-o"
            | "--cfg"
            | "--check-cfg"
            | "--target"
            | "--sysroot"
            | "--output"
            | "--crate-type"
            | "--crate-name"
            | "--color"
            | "--error-format"
            | "--edition"
            | "--test-run-directory"
            | "--test-args"
            | "--extern"
            | "--persist-doctests"
            | "--markdown-css"
            | "--markdown-playground-url"
    )
}

// ---------------------------------------------------------------------------
// Snippets
// ---------------------------------------------------------------------------

#[derive(Default, Clone, Copy)]
struct Attrs {
    no_run: bool,
    ignore: bool,
    compile_fail: bool,
    test_harness: bool,
    should_panic: bool,
}

struct Snippet {
    label: String,
    code: String,
    attributes: Attrs,
    edition: Option<String>,
    warnings: Vec<String>,
}

/// Every Rust fence in one file's doc comments, in source order.
fn snippets(path: &Path, display: &str, host: &str) -> Vec<Snippet> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.split('\n').collect();
    let mut found = Vec::new();
    for (inner, entries) in doc_blocks(&lines) {
        for (opening, tag, body) in fences(&entries) {
            let Some((attributes, warnings)) = parse_tag(&tag, host) else {
                continue;
            };
            let name = if inner { String::new() } else { item_name(&lines, entries[entries.len() - 1].physical) };
            let edition = split_words(&tag).iter().find_map(|word| edition_word(word)).map(str::to_owned);
            let code = body.iter().map(|line| hidden(line)).collect::<Vec<_>>().join("\n");
            // rustdoc marks the two tags that do not run the snippet they compiled.
            let suffix = if attributes.compile_fail {
                " - compile fail"
            } else if attributes.no_run {
                " - compile"
            } else {
                ""
            };
            // rustdoc names an inner (`//!`) fence without an item: `lib.rs - (line 1)`.
            let label = if name.is_empty() {
                format!("{display} - (line {opening}){suffix}")
            } else {
                format!("{display} - {name} (line {opening}){suffix}")
            };
            found.push(Snippet { label, code, attributes, edition, warnings });
        }
    }
    found
}

fn edition_word(word: &str) -> Option<&'static str> {
    match word {
        "edition2015" => Some("2015"),
        "edition2018" => Some("2018"),
        "edition2021" => Some("2021"),
        "edition2024" => Some("2024"),
        _ => None,
    }
}

/// One doc-comment line: the line a row names, the line the item is found below,
/// and the text the fence sits in.
struct DocLine {
    /// rustdoc's own number for this line. A line comment is numbered by its
    /// physical line; a `/** */` block whose opener line is bare excludes that
    /// line from the count, so its lines are one lower — measured, not assumed: a
    /// fence on physical line 4 of a bare block is reported at 3, and one on 10 at
    /// 9. An opener line that carries the summary is the document's first line, and
    /// the lines under it keep their physical numbers.
    reported: usize,
    physical: usize,
    text: String,
}

/// Contiguous doc-comment blocks: `(inner, lines)`, where `inner` is `//!`/`/*!`
/// (a module's document) rather than `///`/`/** */` (its next item's).
///
/// Both of rustdoc's spellings are read: a line comment (`///`, `//!`) and a block
/// comment (`/** */`, `/*! */`), whose lines lose the leading `*` the way rustdoc
/// strips it. A fence rustdoc runs must never be invisible here — a stage that
/// collects nothing and reports `ok` is the wrong answer this whole module exists
/// to avoid.
fn doc_blocks(lines: &[&str]) -> Vec<(bool, Vec<DocLine>)> {
    let mut blocks: Vec<(bool, Vec<DocLine>)> = Vec::new();
    let mut open: Option<usize> = None;
    let mut block: Option<(bool, bool)> = None;
    for (index, raw) in lines.iter().enumerate() {
        let physical = index + 1;
        let text = raw.trim_start();
        if let Some((inner, bare_opener)) = block {
            let closed_at = text.find("*/");
            let content = match closed_at {
                Some(at) => &text[..at],
                None => text,
            };
            let content = strip_block_star(content);
            let number = block_line(physical, bare_opener);
            push_line(&mut blocks, &mut open, inner, DocLine { reported: number, physical, text: content });
            if closed_at.is_some() {
                block = None;
            }
            continue;
        }
        if let Some(rest) = text.strip_prefix("/**") {
            // `/***/` is an empty document, and `/*** text */` is rustdoc's too.
            if let Some(at) = rest.find("*/") {
                let content = strip_block_star(&rest[..at]);
                push_line(&mut blocks, &mut open, false, DocLine { reported: physical, physical, text: content });
            } else {
                let bare = rest.trim().is_empty();
                push_line(&mut blocks, &mut open, false, DocLine { reported: block_line(physical, bare), physical, text: strip_block_star(rest) });
                block = Some((false, bare));
            }
            continue;
        }
        if let Some(rest) = text.strip_prefix("/*!") {
            if let Some(at) = rest.find("*/") {
                let content = strip_block_star(&rest[..at]);
                push_line(&mut blocks, &mut open, true, DocLine { reported: physical, physical, text: content });
            } else {
                let bare = rest.trim().is_empty();
                push_line(&mut blocks, &mut open, true, DocLine { reported: block_line(physical, bare), physical, text: strip_block_star(rest) });
                block = Some((true, bare));
            }
            continue;
        }
        if text.starts_with("///") || text.starts_with("//!") {
            let inner = text.starts_with("//!");
            let content = text[3..].to_owned();
            push_line(&mut blocks, &mut open, inner, DocLine { reported: physical, physical, text: content });
            continue;
        }
        if text.starts_with("//") {
            continue;
        }
        open = None;
    }
    blocks
}

/// Append one doc line to the open block, or open a new one.
fn push_line(blocks: &mut Vec<(bool, Vec<DocLine>)>, open: &mut Option<usize>, inner: bool, line: DocLine) {
    match *open {
        Some(at) if blocks[at].0 == inner => blocks[at].1.push(line),
        _ => {
            blocks.push((inner, vec![line]));
            *open = Some(blocks.len() - 1);
        }
    }
}

/// rustdoc's line number for a line of a block doc comment: one lower than the
/// physical line when the opener line carried nothing (`/**` alone), and the
/// physical line itself when it did (`/** Summary.`), whose own line is the
/// document's first. Measured on both geometries, with a fence on the opener line
/// included — an opener holding content does not shift the lines under it.
fn block_line(physical: usize, bare_opener: bool) -> usize {
    if bare_opener {
        physical.saturating_sub(1)
    } else {
        physical
    }
}

/// A block doc comment's `*` gutter: rustdoc strips it, so `/** * assert!(x) */`
/// holds the snippet `assert!(x)` and not `* assert!(x)`.
fn strip_block_star(text: &str) -> String {
    let trimmed = text.trim_start();
    match trimmed.strip_prefix('*') {
        Some(rest) => rest.to_owned(),
        None => trimmed.to_owned(),
    }
}

/// The fenced blocks a doc block holds: `(opening line, tag, body lines)`.
fn fences(entries: &[DocLine]) -> Vec<(usize, String, Vec<String>)> {
    let mut open: Option<(usize, String, Vec<String>)> = None;
    let mut found = Vec::new();
    for line in entries {
        let stripped = line.text.trim();
        match open.as_mut() {
            None => {
                if fence_marker(stripped).is_some() {
                    open = Some((line.reported, stripped[3..].trim().to_owned(), Vec::new()));
                }
            }
            Some((_, _, body)) => match fence_marker(stripped) {
                // A closing fence carries nothing after its marker.
                Some(_) if stripped[3..].trim().is_empty() => found.push(open.take().expect("open")),
                _ => body.push(line.text.clone()),
            },
        }
    }
    found
}

fn fence_marker(text: &str) -> Option<&str> {
    ["```", "~~~"].into_iter().find(|marker| text.starts_with(marker))
}

/// rustdoc's hidden-line marker: `# ` is compiled and not shown, `##` is a
/// literal `#`.
fn hidden(line: &str) -> String {
    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    if trimmed.starts_with("##") {
        return format!("{indent}{}", &trimmed[1..]);
    }
    if let Some(rest) = trimmed.strip_prefix("# ") {
        return format!("{indent}{rest}");
    }
    if trimmed == "#" {
        return indent.to_owned();
    }
    line.to_owned()
}

/// The name of the item a `///` block documents: the first item below it.
fn item_name(lines: &[&str], last_doc_line: usize) -> String {
    for line in lines.iter().skip(last_doc_line) {
        let text = line.trim();
        // A doc line of either spelling — `//`, `/*`, `*/`, and the `*` gutter of a
        // block comment — is not the item the block documents: the scan continues
        // past it to the declaration. No item head begins with any of them.
        if text.is_empty()
            || text.starts_with("#[")
            || text.starts_with("//")
            || text.starts_with("/*")
            || text.starts_with('*')
        {
            continue;
        }
        return item_of(line);
    }
    String::new()
}

/// The name rustdoc gives the item a declaration line introduces, walked the way an
/// item head is written: visibility and modifiers first, then the keyword that owns
/// it. An item rustdoc has no name for — an `extern` block, a braced `use` — is the
/// empty string, which a row prints as `lib.rs - (line N)`.
///
/// The forms were measured against rustdoc 1.100 rather than guessed: `impl S` and
/// `impl Tr for S` both name `S` (the self type, not the trait), `impl<A, B> P<A, B>`
/// names `P<A,B>` with rustdoc's own spacing, `use m::f` names `f` and `use m::f as g`
/// names `g`, and a braced `use m::{a, b}` names nothing.
fn item_of(line: &str) -> String {
    const KEYWORDS: [&str; 10] =
        ["fn", "struct", "enum", "trait", "mod", "union", "type", "const", "static", "macro_rules!"];
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index];
        // `impl<T>` and `pub(crate)` are one token: the head is what precedes the
        // generic parameters or the visibility's arguments.
        let bare = token.split(['(', '<']).next().unwrap_or(token);
        if KEYWORDS.contains(&bare) {
            let name = tokens.get(index + 1).copied().unwrap_or_default();
            let name: String = name.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            return name;
        }
        match bare {
            // `impl<T> Tr for P<T> where ..` names the self type, and rustdoc prints it
            // the way its own path display does, with the arguments' commas tight.
            "impl" => return impl_name(&line[line.find("impl").unwrap_or(0) + "impl".len()..]),
            "use" => return use_name(&tokens[index + 1..]),
            // An `extern` block has no name of its own to name the row by.
            "extern" if tokens.get(index + 1) == Some(&"{") => return String::new(),
            _ => {}
        }
        if !matches!(bare, "pub" | "unsafe" | "async" | "const" | "extern") && !token.starts_with("pub(") && !token.starts_with('"') {
            return String::new();
        }
        index += 1;
    }
    String::new()
}

/// The self type of an `impl`, as rustdoc prints it: the impl's own parameters and
/// any `for Trait` prefix dropped, `where` and the body cut off.
fn impl_name(rest: &str) -> String {
    let mut text = rest.trim_start();
    if text.starts_with('<') {
        text = after_balanced(text).trim_start();
    }
    // `impl Tr for Foo` names `Foo`: the type after the `for` at the head's depth.
    let mut depth = 0i32;
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < text.len() {
        match bytes[at] {
            b'<' | b'(' | b'[' => depth += 1,
            b'>' | b')' | b']' => depth -= 1,
            b'{' if depth == 0 => {
                text = &text[..at];
                break;
            }
            b'w' if depth == 0 && text[at..].starts_with("where") && (at == 0 || text.as_bytes()[at - 1].is_ascii_whitespace()) => {
                text = &text[..at];
                break;
            }
            _ => {}
        }
        at += 1;
    }
    let text = match text.split_once(" for ") {
        Some((_, self_type)) => self_type,
        None => text,
    };
    text.trim().replace(", ", ",").replace(",  ", ",")
}

/// Skip a balanced `<...>` group, returning what follows it.
fn after_balanced(text: &str) -> &str {
    let mut depth = 0i32;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'<' => depth += 1,
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    return &text[at + 1..];
                }
            }
            _ => {}
        }
    }
    ""
}

/// The name a `use` introduces: its last segment, or the alias when it has one. A
/// braced list imports several names, which rustdoc does not name a row by.
fn use_name(tokens: &[&str]) -> String {
    let mut path = String::new();
    let mut alias: Option<String> = None;
    let mut pending_alias = false;
    for token in tokens {
        if *token == "as" {
            pending_alias = true;
            continue;
        }
        if pending_alias {
            alias = Some(token.trim_end_matches(';').to_owned());
            break;
        }
        path.push_str(token);
        if token.contains('{') || token.contains(';') {
            break;
        }
    }
    let path = path.trim_end_matches(';');
    if path.contains('{') || path.is_empty() {
        return String::new();
    }
    if let Some(alias) = alias {
        return alias;
    }
    path.rsplit("::").next().unwrap_or(path).to_owned()
}

/// `(attributes, warnings)` for one fence tag; `None` means the fence is not Rust.
///
/// rustdoc's rule, measured word by word: an explicit `rust` makes a fence Rust;
/// otherwise its *first* word decides, and the first word is the language slot — a
/// Rust attribute there makes it Rust, an edition makes it Rust as long as every
/// word is known, and anything else (`text`, `sh`, `toml`, `playground`,
/// `only-x86_64`, a typo) is a foreign-language marker, so the fence is skipped
/// exactly as rustdoc skips it.
fn parse_tag(tag: &str, host: &str) -> Option<(Attrs, Vec<String>)> {
    let words = split_words(tag);
    if words.is_empty() {
        return Some((Attrs::default(), Vec::new()));
    }
    let explicit = words.iter().any(|word| word == "rust");
    let unknown = words.iter().any(|word| !recognized(word));
    let first = words[0].as_str();
    let rust = explicit
        || RUST_ATTRIBUTES.contains(&first)
        || should_panic_word(first)
        || first == STANDALONE
        || ignore_target(first).is_some()
        || (edition_word(first).is_some() && !unknown);
    if !rust {
        return None;
    }
    let mut attributes = Attrs::default();
    let mut warnings = Vec::new();
    for word in &words {
        let word = word.as_str();
        if word == "rust" || word == STANDALONE {
            continue;
        }
        if RUST_ATTRIBUTES.contains(&word) {
            match word {
                "no_run" => attributes.no_run = true,
                "ignore" => attributes.ignore = true,
                "compile_fail" => attributes.compile_fail = true,
                _ => attributes.test_harness = true,
            }
        } else if should_panic_word(word) {
            attributes.should_panic = true;
        } else if HARMLESS.contains(&word) || only_target(word).is_some() || error_code(word) {
            continue;
        } else if let Some(target) = ignore_target(word) {
            // `ignore-<target>` ignores when the host triple *contains* the word,
            // which is rustdoc's rule: `ignore-linux` ignores here, `ignore-darwin`
            // does not.
            if host.contains(target) {
                attributes.ignore = true;
            }
        } else if edition_word(word).is_none() {
            warnings.push(word.to_owned());
        }
    }
    Some((attributes, warnings))
}

/// The tag's words, split on commas and whitespace outside quotes and brackets:
/// rustdoc accepts either separator, and `should_panic(expected = "a, b")` holds
/// both inside one argument.
fn split_words(tag: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    for character in tag.chars() {
        if let Some(open) = quote {
            if character == open {
                quote = None;
            }
            current.push(character);
        } else if character == '"' || character == '\'' {
            quote = Some(character);
            current.push(character);
        } else if "([{".contains(character) {
            depth += 1;
            current.push(character);
        } else if ")]}".contains(character) {
            depth = depth.saturating_sub(1);
            current.push(character);
        } else if depth == 0 && (character == ',' || character.is_whitespace()) {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words.into_iter().map(|word| word.trim().to_owned()).filter(|word| !word.is_empty()).collect()
}

fn should_panic_word(word: &str) -> bool {
    match word.strip_prefix("should_panic") {
        Some(rest) => {
            let rest = rest.trim_start();
            rest.is_empty() || (rest.starts_with('(') && rest.ends_with(')'))
        }
        None => false,
    }
}

fn ignore_target(word: &str) -> Option<&str> {
    word.strip_prefix("ignore-")
}

fn only_target(word: &str) -> Option<&str> {
    word.strip_prefix("only-")
}

fn error_code(word: &str) -> bool {
    let mut characters = word.chars();
    characters.next() == Some('E') && word.len() > 1 && characters.all(|c| c.is_ascii_digit())
}

/// Whether rustdoc knows this tag word at all.
fn recognized(word: &str) -> bool {
    word == "rust"
        || RUST_ATTRIBUTES.contains(&word)
        || edition_word(word).is_some()
        || HARMLESS.contains(&word)
        || word == STANDALONE
        || should_panic_word(word)
        || ignore_target(word).is_some()
        || only_target(word).is_some()
        || error_code(word)
}

// ---------------------------------------------------------------------------
// Which files hold doc comments
// ---------------------------------------------------------------------------

/// The root file and every module file a `mod x;` declaration reaches from it,
/// once each.
fn module_files(root: &Path) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    let mut queue = vec![absolute(root)];
    while !queue.is_empty() {
        let path = queue.remove(0);
        if !seen.insert(path.clone()) || !path.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        order.push(path.clone());
        let mut attribute_path: Option<String> = None;
        for line in text.lines() {
            let text = line.trim();
            if let Some(rest) = text.strip_prefix("#[path") {
                if let Some(value) = quoted(rest) {
                    attribute_path = Some(value);
                    continue;
                }
            }
            if let Some(name) = module_declaration(text) {
                if let Some(found) = module_file(&path, &name, attribute_path.as_deref()) {
                    queue.push(found);
                }
            }
            if !text.is_empty() {
                attribute_path = None;
            }
        }
    }
    order
}

fn quoted(text: &str) -> Option<String> {
    let start = text.find('"')? + 1;
    let end = text[start..].find('"')? + start;
    Some(text[start..end].to_owned())
}

/// `mod name;`, with any visibility in front of it.
fn module_declaration(text: &str) -> Option<String> {
    let mut rest = text;
    if let Some(tail) = rest.strip_prefix("pub") {
        rest = tail.trim_start();
        if let Some(tail) = rest.strip_prefix('(') {
            rest = tail.split_once(')').map(|(_, rest)| rest.trim_start()).unwrap_or(rest);
        }
    }
    let rest = rest.strip_prefix("mod ")?;
    let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    let tail = rest[name.len()..].trim_start();
    (tail == ";" && !name.is_empty()).then_some(name)
}

/// The file a `mod name;` declaration loads, given the file that declares it.
fn module_file(current: &Path, name: &str, attribute_path: Option<&str>) -> Option<PathBuf> {
    let base = current.parent()?;
    if let Some(attribute) = attribute_path {
        let found = base.join(attribute);
        return found.is_file().then_some(found);
    }
    let flat = base.join(format!("{name}.rs"));
    if flat.is_file() {
        return Some(flat);
    }
    let nested = base.join(name).join("mod.rs");
    nested.is_file().then_some(nested)
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|cwd| cwd.join(path)).unwrap_or_else(|_| path.to_path_buf())
    }
}

/// rustdoc names a snippet by its path from the directory cargo runs the stage in:
/// `dep/src/lib.rs - add (line 12)`.
fn display_path(path: &Path) -> String {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    match path.strip_prefix(&cwd) {
        Ok(relative) => relative.display().to_string(),
        Err(_) => path.display().to_string(),
    }
}

// ---------------------------------------------------------------------------
// Compiling and running one snippet
// ---------------------------------------------------------------------------

/// A snippet with no `fn main` runs inside one, as rustdoc's harness does.
fn wrap(code: &str) -> String {
    if has_main(code) {
        code.to_owned()
    } else {
        format!("fn main() {{\n{code}\n}}\n")
    }
}

/// rustdoc's `partition_source`: the leading run of blank and `#![…]` lines is
/// the snippet's *crate* attributes, and rustdoc hoists them above the program it
/// generates. So `#![allow(unused_variables)]` written at the top of a fence
/// applies to the wrapper, `#![no_std]` makes the whole doctest crate `no_std`,
/// and an attribute a block cannot hold still lands where rustc reads it. The run
/// ends at the first line that is neither: from there the text is code, which is
/// why an inner attribute *after a statement* is rustc's "an inner attribute is
/// not permitted in this context" rather than an attribute at all.
fn partition_source(code: &str) -> (String, String) {
    let mut attributes = String::new();
    let mut body = String::new();
    let mut ended = false;
    for line in code.split('\n') {
        let trimmed = line.trim();
        let header = !ended && (trimmed.is_empty() || trimmed.starts_with("#!["));
        if header {
            attributes.push_str(line);
            attributes.push('\n');
        } else {
            ended = true;
            body.push_str(line);
            body.push('\n');
        }
    }
    (attributes, body)
}

fn has_main(code: &str) -> bool {
    let blanked = code_only(code);
    let haystack = String::from_utf8_lossy(&blanked);
    let mut rest = haystack.as_ref();
    while let Some(at) = rest.find("fn") {
        let after_open = rest[at + 2..].trim_start();
        if let Some(tail) = after_open.strip_prefix("main") {
            let boundary = tail.chars().next().is_none_or(|character| !(character.is_alphanumeric() || character == '_'));
            let before = rest[..at].chars().next_back();
            let opens_item = before.is_none_or(|character| !(character.is_alphanumeric() || character == '_'));
            if boundary && opens_item {
                return true;
            }
        }
        rest = &rest[at + 2..];
    }
    false
}

/// `code` with comments and string literals blanked to spaces, newlines kept.
///
/// `fn main` written in a snippet's prose — `// the fn main below is yours`, or
/// `let s = "fn main() {}";` — is not an entry point, and treating it as one skips
/// the `fn main` wrapper and leaves the snippet's statements at item level. Rustdoc
/// passes that snippet; a stage that reports it failed is a verdict about a program
/// rustdoc accepted.
fn code_only(code: &str) -> Vec<u8> {
    let bytes = code.as_bytes();
    let mut out = bytes.to_vec();
    let mut index = 0;
    let mut depth = 0usize;
    while index < bytes.len() {
        if depth > 0 {
            if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                depth -= 1;
                out[index] = b' ';
                out[index + 1] = b' ';
                index += 2;
            } else if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
                depth += 1;
                out[index] = b' ';
                out[index + 1] = b' ';
                index += 2;
            } else {
                if bytes[index] != b'\n' {
                    out[index] = b' ';
                }
                index += 1;
            }
            continue;
        }
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    out[index] = b' ';
                    index += 1;
                }
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                depth = 1;
                out[index] = b' ';
                out[index + 1] = b' ';
                index += 2;
            }
            b'r' | b'b' if raw_string_hashes(bytes, index).is_some() => {
                let (start, hashes) = raw_string_hashes(bytes, index).expect("checked");
                let mut cursor = start;
                while cursor < bytes.len() {
                    out[cursor] = b' ';
                    if bytes[cursor] == b'"' && closes_raw_string(bytes, cursor + 1, hashes) {
                        out[cursor] = b' ';
                        cursor += 1 + hashes;
                        break;
                    }
                    cursor += 1;
                }
                index = cursor;
            }
            b'"' => {
                out[index] = b' ';
                index += 1;
                while index < bytes.len() {
                    if bytes[index] == b'\\' {
                        out[index] = b' ';
                        if index + 1 < bytes.len() {
                            out[index + 1] = b' ';
                        }
                        index += 2;
                        continue;
                    }
                    let closed = bytes[index] == b'"';
                    out[index] = b' ';
                    index += 1;
                    if closed {
                        break;
                    }
                }
            }
            _ => index += 1,
        }
    }
    out
}

/// `Some((index of the opening quote, hashes))` when a raw string starts here.
fn raw_string_hashes(bytes: &[u8], index: usize) -> Option<(usize, usize)> {
    let mut cursor = index;
    if bytes[cursor] == b'b' {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'r') {
        return None;
    }
    cursor += 1;
    let mut hashes = 0;
    while bytes.get(cursor) == Some(&b'#') {
        hashes += 1;
        cursor += 1;
    }
    (bytes.get(cursor) == Some(&b'"')).then_some((cursor, hashes))
}

fn closes_raw_string(bytes: &[u8], index: usize, hashes: usize) -> bool {
    (0..hashes).all(|offset| bytes.get(index + offset) == Some(&b'#'))
}

/// Compile one snippet: the executable, or `None` with the diagnostics kept in the
/// scratch directory for the failure row.
fn compile(work: &Path, snippet: &Snippet, flags: &Flags, index: usize) -> Option<PathBuf> {
    let stem = format!("snippet{index}");
    let source = work.join(format!("{stem}.rs"));
    let binary = work.join(&stem);
    let harness = snippet.attributes.test_harness;
    // `test_harness` is a harness build: the snippet holds its own `#[test]`s and
    // its entry point comes from the harness, so it is not wrapped.
    let (attributes, code) = partition_source(&snippet.code);
    let text = match harness {
        true => format!("{attributes}{code}"),
        false => format!("{attributes}{}", wrap(&code)),
    };
    std::fs::write(&source, text).ok()?;
    let edition = snippet.edition.as_deref().unwrap_or(&flags.edition);
    let mut command = Command::new(crate::compiler_exe());
    command
        .arg(format!("--edition={edition}"))
        .arg("--crate-type")
        .arg("bin")
        .arg("--crate-name")
        .arg(&stem)
        .arg("-o")
        .arg(&binary);
    // A fence rustdoc will not run is compiled with the two lints that only
    // report a trap the program would hit at run time at their allowed level:
    // `no_run` documents a shape, and `let n: i64 = 1 / 0;` under it compiles
    // there. A fence rustdoc *does* run keeps the lint, because rustc reports the
    // trap when it would actually happen: the same fence without `no_run` is
    // `error: this operation will panic at runtime` in both compilers (measured
    // against rustdoc 1.100 on both spellings, and on `5 % 0`, `a[5]`,
    // `127i8 + 1` and `-x` on `i8::MIN`, which follow the same rule). A literal
    // too large for its type (`let x: u8 = 300;`) is an error in both either way,
    // so the allowance is these two by name and nothing wider.
    if snippet.attributes.no_run && !snippet.attributes.compile_fail {
        command.arg("-A").arg("unconditional_panic").arg("-A").arg("arithmetic_overflow");
    }
    if harness {
        command.arg("--test");
    }
    for extern_ in &flags.externs {
        command.arg("--extern").arg(extern_);
    }
    for library in &flags.libraries {
        command.arg("-L").arg(library);
    }
    for cfg in &flags.cfgs {
        command.arg("--cfg").arg(cfg);
    }
    command.arg(&source);
    let output = command.current_dir(flags.run_dir.clone().unwrap_or_else(|| work.to_path_buf())).output().ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let _ = std::fs::write(work.join(format!("{stem}.diagnostics")), text);
    // A compiler that reports success and writes no executable has not built the
    // snippet, and a stage that called that a pass would report a verdict about a
    // program nobody ran.
    (output.status.success() && binary.is_file()).then_some(binary)
}

fn diagnostics(work: &Path, index: usize) -> String {
    std::fs::read_to_string(work.join(format!("snippet{index}.diagnostics")))
        .unwrap_or_else(|_| "the snippet was refused with no diagnostics\n".to_owned())
}

// ---------------------------------------------------------------------------
// Scratch space
// ---------------------------------------------------------------------------

/// The stage's scratch directory, removed however the stage ends.
struct Work {
    dir: PathBuf,
}

impl Work {
    fn create() -> Option<Work> {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let serial = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let phase = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.subsec_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("bustc-doctest-{}-{serial}-{phase}", std::process::id()));
        std::fs::create_dir_all(&dir).ok()?;
        Some(Work { dir })
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
