//! The language core, against rustc: the differential corpus.
//!
//! `compiler/corpus/src/bin` holds fifty-six programs that exercise exactly the
//! `compiler/corpus/src/bin` holds fifty-one programs that exercise exactly the
//! constructs this layer implements — parameters and return types, typed and
//! inferred locals, integer and float arithmetic, comparison, calls (recursive,
//! mutual and forward), `if`/`else`, `while`, `loop`, `break`/`continue`, early
//! `return`, `println!` of integers and bools, structs (named, tuple and unit),
//! enums with payloads, `match` over a known set, inherent methods and `&T`
//! signatures, modules and `use`, and arrays and slices — `[T; N]` with its
//! literal and repeat forms, indexing with a run-time bounds check, `&[T]`
//! coercion and subslices, and `for` over a range and over a slice. Each one is built **twice
//! through the interface a build system uses** — once with `RUSTC` naming this
//! compiler and once with rustc — and the two executables' stdout and exit status
//! are compared. A construct that compiles here but prints something else is the
//! failure this test exists to catch, and it is a red check rather than a
//! discovery.
//!
//! `compiler/corpus/refusals` is the other half: one construct per file, each
//! with the code it must carry in `refusals.tsv`. Those are compiled by `bustc`
//! directly (a refusal has no artifact to run) and asserted to exit 1 with that
//! code and a message naming what it met. A row whose code is one of rustc's
//! (`E…`) is also compiled by rustc, which has to refuse it under that code: a
//! table that only ever compares this compiler with itself would keep a wrong code
//! green, which is how `E0580` survived a round here.
//!
//! It needs `rustc`, `cc` and an LLVM IR assembler (`llc` or `clang`), which are
//! the tools the shipped build requires; their absence fails the test rather than
//! skipping it — a check that cannot be required is not a gate.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-corpus-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// `cargo build --offline` with one compiler standing where rustc stands.
fn cargo_build(corpus: &Path, target: &Path, rustc: &Path) -> Output {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .arg("build")
        .arg("--offline")
        .current_dir(corpus)
        .env("RUSTC", rustc)
        .env("CARGO_TARGET_DIR", target)
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP")
        .output()
        .expect("cargo runs")
}

/// Every program in the corpus, by its binary's name.
///
/// A program is one file, or a directory whose root source is `main.rs` — a crate
/// with modules is more than one file, and `p28_modules` is one.
fn programs(corpus: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(corpus.join("src/bin"))
        .expect("the corpus has src/bin")
        .map(|entry| entry.expect("a directory entry").path())
        .map(|path| {
            if path.extension().is_some_and(|ext| ext == "rs") {
                return path.file_stem().unwrap().to_string_lossy().into_owned();
            }
            // A crate with modules is a directory whose root is `main.rs`. Anything
            // else in `src/bin` is a program nobody would build, so it fails here
            // rather than being dropped from the count the assertion below makes.
            assert!(
                path.join("main.rs").is_file(),
                "{} is in src/bin and is neither a `.rs` program nor a directory with `main.rs`",
                path.display()
            );
            path.file_name().unwrap().to_string_lossy().into_owned()
        })
        .collect();
    names.sort();
    names
}

fn run(binary: &Path) -> (String, Option<i32>) {
    let output = Command::new(binary).output().expect("the binary runs");
    (String::from_utf8_lossy(&output.stdout).into_owned(), output.status.code())
}

#[test]
fn every_corpus_program_prints_what_rustc_prints() {
    let corpus = repo_corpus();
    let names = programs(&corpus);
    // An exact count, so a program cannot vanish unseen: the corpus grows with
    // the language, and growing it means editing this number as well, which is
    // the moment to notice one that went missing.
    assert_eq!(names.len(), 56, "the corpus is fifty-six programs: {names:?}");
    assert_eq!(names.len(), 54, "the corpus is fifty-four programs: {names:?}");

    let work = scratch("diff");
    let busty_target = work.join("busty");
    let rustc_target = work.join("rustc");

    let built = cargo_build(&corpus, &busty_target, &bustc());
    assert!(
        built.status.success(),
        "the corpus does not build with this compiler:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let reference = cargo_build(&corpus, &rustc_target, Path::new("rustc"));
    assert!(
        reference.status.success(),
        "the corpus does not build with rustc, so it is not a corpus:\n{}",
        String::from_utf8_lossy(&reference.stderr)
    );

    let mut printed_lines = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for name in &names {
        let ours = busty_target.join("debug").join(name);
        let theirs = rustc_target.join("debug").join(name);
        assert!(ours.exists(), "this compiler produced no binary for {name}");
        assert!(theirs.exists(), "rustc produced no binary for {name}");
        let (our_stdout, our_exit) = run(&ours);
        let (their_stdout, their_exit) = run(&theirs);
        printed_lines += our_stdout.lines().count();
        if our_stdout != their_stdout {
            failures.push(format!(
                "{name}: stdout differs\n  busty: {our_stdout:?}\n  rustc: {their_stdout:?}"
            ));
        }
        if our_exit != their_exit {
            failures.push(format!("{name}: exit {our_exit:?} here, {their_exit:?} with rustc"));
        }
    }
    // A corpus that printed nothing would pass every comparison it makes.
    assert!(printed_lines >= 80, "the corpus printed {printed_lines} lines; it is not exercising anything");
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));

    let _ = std::fs::remove_dir_all(&work);
}

/// The first error-level diagnostic's `(code, message)` in a JSON line stream.
/// The line the first coded error's primary span starts on, or 0 when it names
/// none. A refusal about a construct has a place in the source; one about the crate
/// (a missing `main`) does not, which is why this is read per row rather than
/// assumed.
fn first_error_line(output: &str) -> u32 {
    for line in output.lines() {
        let line = line.trim();
        if !line.starts_with('{') || !line.contains("\"level\":\"error\"") {
            continue;
        }
        if !line.contains("\"code\":{\"code\":") {
            continue;
        }
        let at = line.find("\"line_start\":").map(|at| at + "\"line_start\":".len());
        let Some(at) = at else { continue };
        let digits: String = line[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
        return digits.parse().unwrap_or(0);
    }
    0
}

fn first_error_code(output: &str) -> Option<(String, String)> {
    for line in output.lines() {
        let line = line.trim();
        if !line.starts_with('{') || !line.contains("\"level\":\"error\"") {
            continue;
        }
        // The summary line ("aborting due to N previous error(s)") is an error with
        // no code, and it is written last; a `?` on the search turned the first real
        // error into "no error-level diagnostic" instead of reporting its code.
        let Some(code_at) = line.find("\"code\":{\"code\":\"").map(|at| at + "\"code\":{\"code\":\"".len()) else {
            continue;
        };
        let code = line.get(code_at..).and_then(|rest| rest.split('"').next());
        let message = line
            .find("\"message\":\"")
            .map(|at| at + "\"message\":\"".len())
            .and_then(|at| line.get(at..))
            .and_then(|rest| rest.split('"').next());
        if let (Some(code), Some(message)) = (code, message) {
            return Some((code.to_owned(), message.to_owned()));
        }
    }
    None
}

#[test]
fn every_refusal_carries_its_code_and_names_what_it_met() {
    let corpus = repo_corpus();
    let table = std::fs::read_to_string(corpus.join("refusals.tsv")).expect("the refusal table");
    let entries: Vec<(String, String, String)> = table
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(|line| {
            let mut fields = line.split('\t');
            (
                fields.next().expect("a file").trim().to_owned(),
                fields.next().expect("a code").trim().to_owned(),
                fields.next().expect("a phrase").trim().to_owned(),
            )
        })
        .collect();
    // Exact, for the same reason as the program count: a row that disappears is a
    // construct the table no longer says it refuses. It falls only when a construct
    // moves to `src/bin` — `cast.rs` and `reference_type.rs` did, as the two
    // programs above them in that directory now show the surface they exercised.
    assert_eq!(entries.len(), 177, "the refusal table has {} entries", entries.len());
    assert_eq!(entries.len(), 172, "the refusal table has {} entries", entries.len());

    let out = scratch("refusals");
    let mut failures: Vec<String> = Vec::new();
    for (file, code, phrase) in &entries {
        let source = corpus.join("refusals").join(file);
        assert!(source.exists(), "the refusal table names {file}, which is not in refusals/");
        let output = Command::new(bustc())
            .args(["--crate-name", "refusal", "--edition=2024", "--crate-type", "bin", "--emit=link"])
            .args(["--error-format=json", "--out-dir"])
            .arg(&out)
            .arg(&source)
            .output()
            .expect("bustc runs");
        let stderr = String::from_utf8_lossy(&output.stderr);
        // rustc's status for a crate that does not compile is 1.
        if output.status.code() != Some(1) {
            failures.push(format!("{file}: exit {:?}, not 1\n{stderr}", output.status.code()));
            continue;
        }
        // One refusal is one diagnostic: a second error at the same site is a
        // cascade the reader has to sort out, and an internal-invariant code
        // (`BUSTY001`) among them is a bug wearing the refusal's exit status. Both
        // were invisible while this test read only the first coded error.
        let error_lines: Vec<&str> = stderr
            .lines()
            .filter(|line| line.contains("\"level\":\"error\""))
            .filter(|line| line.contains("\"code\":{\"code\":"))
            .collect();
        if error_lines.len() != 1 {
            failures.push(format!("{file}: {} error-level diagnostics, expected 1:\n{stderr}", error_lines.len()));
            continue;
        }
        if error_lines[0].contains("\"BUSTY001\"") {
            failures.push(format!("{file}: an internal-invariant code reached a user program:\n{stderr}"));
            continue;
        }
        match first_error_code(&stderr) {
            None => failures.push(format!("{file}: no error-level diagnostic in:\n{stderr}")),
            Some((found, message)) => {
                if &found != code {
                    failures.push(format!("{file}: code {found}, expected {code} ({message})"));
                }
                // A size refusal is about a construct the source wrote, so it names the
                // line that wrote it. The rule is keyed on the message rather than on
                // the code because `BUSTY002` also carries refusals about the crate
                // (`a block nested more than 12 levels deep`), which have no line to
                // name. This is the property a refusal rendered with no span at all
                // passes: the element bound printed at 0:0 twice and every suite stayed
                // green, because nothing read the span.
                if found == "BUSTY002" && message.contains("elements") && first_error_line(&stderr) == 0 {
                    failures.push(format!("{file}: a size refusal names no line: {message}"));
                }
                if !message.contains(phrase) {
                    failures.push(format!("{file}: message does not name `{phrase}`: {message}"));
                }
            }
        }
        // A refusal that also wrote an artifact would be a half-built crate, and
        // the object files are artifacts too: this build emits one object per item
        // before the link, so a refusal has to leave the output directory empty
        // rather than leave an object behind that a build could pick up.
        let ours: Vec<String> = std::fs::read_dir(&out)
            .expect("the output directory")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        if !ours.is_empty() {
            failures.push(format!("{file}: refused and still wrote {ours:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));

    let _ = std::fs::remove_dir_all(&out);
}

/// Every `E…` code in the table is rustc's, so rustc has to refuse each of those
/// constructs under that code. This is the half a self-comparison cannot check:
/// `E0580` for a `main` with the wrong return type was wrong for a round because
/// nothing asked rustc what it says.
#[test]
fn every_rustc_code_in_the_table_is_the_code_rustc_gives() {
    let corpus = repo_corpus();
    let table = std::fs::read_to_string(corpus.join("refusals.tsv")).expect("the refusal table");
    let rows: Vec<(String, String)> = table
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(|line| {
            let mut fields = line.split('\t');
            (
                fields.next().expect("a file").trim().to_owned(),
                fields.next().expect("a code").trim().to_owned(),
            )
        })
        .filter(|(_, code)| code.starts_with('E'))
        .collect();
    // Exact, like the other counts: a row added beside a row downgraded to a
    assert_eq!(rows.len(), 89, "the table has {} rows carrying a rustc code", rows.len());
    assert_eq!(rows.len(), 84, "the table has {} rows carrying a rustc code", rows.len());

    let out = scratch("rustc-codes");
    let mut failures: Vec<String> = Vec::new();
    for (file, code) in &rows {
        let source = corpus.join("refusals").join(file);
        assert!(source.exists(), "the refusal table names {file}, which is not in refusals/");
        // A real build, not `--emit=metadata`: the passes that carry
        // `arithmetic_overflow` and `unconditional_panic` do not run for metadata.
        let output = Command::new("rustc")
            .args(["--crate-name", "refusal", "--edition=2024", "--crate-type", "bin"])
            .args(["--error-format=json", "--emit=link", "-o"])
            .arg(out.join("refusal"))
            .arg(&source)
            .output()
            .expect("rustc runs");
        let stderr = String::from_utf8_lossy(&output.stderr);
        if output.status.code() != Some(1) {
            failures.push(format!("{file}: rustc exit {:?}, not 1\n{stderr}", output.status.code()));
            continue;
        }
        let codes: Vec<String> = stderr
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('{') && line.contains("\"level\":\"error\""))
            .filter_map(|line| {
                let at = line.find("\"code\":{\"code\":\"")? + "\"code\":{\"code\":\"".len();
                Some(line.get(at..)?.split('"').next()?.to_owned())
            })
            .collect();
        if !codes.iter().any(|found| found == code) {
            failures.push(format!("{file}: rustc reports {codes:?}, the table says {code}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));

    let _ = std::fs::remove_dir_all(&out);
}

/// The corpus is a promise about this compiler's surface, so the table and the
/// programs have to stay in step with each other: a program whose construct is
/// refused, or a refusal whose construct compiles, is a statement that drifted.
#[test]
fn the_refusal_table_has_no_duplicate_rows() {
    let corpus = repo_corpus();
    let table = std::fs::read_to_string(corpus.join("refusals.tsv")).expect("the refusal table");
    let mut seen: Vec<String> = Vec::new();
    for line in table.lines().filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#')) {
        let file = line.split('\t').next().unwrap_or_default().trim().to_owned();
        assert!(!seen.contains(&file), "{file} appears twice in the refusal table");
        seen.push(file);
    }
    let on_disk: Vec<String> = std::fs::read_dir(corpus.join("refusals"))
        .expect("the refusals directory")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    for file in &on_disk {
        assert!(seen.contains(file), "refusals/{file} is not in refusals.tsv: a refusal nothing asserts");
    }
}
