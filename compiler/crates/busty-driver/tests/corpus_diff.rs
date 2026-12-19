//! The language core, against rustc: the differential corpus.
//!
//! `compiler/corpus/src/bin` holds one program per construct this layer
//! implements — parameters and return types, typed and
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
//! Neither half keeps an exact count. The counts these tests assert are minima
//! from `compiler/corpus/floor.tsv`, and the refusal table is held to the corpus
//! by the bijection between its rows and the files in `refusals/` — so adding a
//! program or a refusal is adding its file, and two branches that each add one
//! touch no line in common.
//!
//! It needs `rustc`, `cc` and an LLVM IR assembler (`llc` or `clang`), which are
//! the tools the shipped build requires; their absence fails the test rather than
//! skipping it — a check that cannot be required is not a gate.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The retirements this tree's own record covers, counted on the eligibility
/// `scripts/check_derived.py` applies: a row of `retirements.tsv` counts when the
/// refusal file it retires is **gone** from `refusals/` and the replacement program
/// it names is **present**. A row whose case came back, or whose replacement is
/// missing, excuses nothing — a stale record must not hold a floor down.
fn recorded_retirements(corpus: &Path) -> usize {
    let Ok(table) = std::fs::read_to_string(corpus.join("retirements.tsv")) else { return 0 };
    table
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let case = fields.next()?.trim();
            let replacement = fields.next()?.trim();
            if case.is_empty() || replacement.is_empty() {
                return None;
            }
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
            let gone = !root.join(case).exists();
            let replaced = root.join(replacement).exists();
            (gone && replaced).then_some(())
        })
        .count()
}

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

/// Whether cargo failed for want of disk rather than for anything in the corpus.
///
/// The corpus is built twice, once per arm, into `scratch()`: two target trees of
/// ~950 programs. On a host whose `/tmp` is a small tmpfs the second arm dies with
/// `Disk quota exceeded (os error 122)` after ten minutes, cargo says nothing about
/// the programs, and the assertion that follows used to read the whole thing as
/// "the corpus does not build with rustc" — infrastructure wearing a defect's shape.
fn out_of_disk(stderr: &str) -> bool {
    ["Disk quota exceeded", "No space left on device", "os error 122", "os error 28"]
        .iter()
        .any(|marker| stderr.contains(marker))
}

/// The base filesystem's free space at `path`, in MB, from `df` rather than a crate.
fn free_mb(path: &Path) -> Option<u64> {
    let output = Command::new("df").arg("-Pk").arg(path).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    // `Filesystem 1024-blocks Used Available Capacity Mounted-on`, one row per mount.
    let available_kb: u64 = text.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    Some(available_kb / 1024)
}

/// What `path` already occupies, in MB: the measurement of what one arm costs.
fn size_mb(path: &Path) -> Option<u64> {
    fn walk(dir: &Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
        entries
            .filter_map(|entry| entry.ok())
            .map(|entry| match entry.metadata() {
                Ok(meta) if meta.is_dir() => walk(&entry.path()),
                Ok(meta) => meta.len(),
                Err(_) => 0,
            })
            .sum()
    }
    path.is_dir().then(|| walk(path) / (1024 * 1024))
}

/// The sentence a failed corpus build earns.
///
/// A disk that ran out is named as the host, with the free space at the scratch
/// directory and what the other arm already cost — never as a defect in the corpus.
fn build_failure(work: &Path, compiler: &str, stderr: &str) -> String {
    if !out_of_disk(stderr) {
        return format!("the corpus does not build with {compiler}:\n{stderr}");
    }
    let free = match free_mb(work) {
        Some(mb) => format!("{mb} MB free"),
        None => "no free-space reading".to_owned(),
    };
    let cost = [work.join("busty"), work.join("rustc")]
        .iter()
        .find_map(|arm| size_mb(arm).map(|mb| format!("{} holds {mb} MB", arm.display())))
        .unwrap_or_else(|| "the other arm's tree is gone".to_owned());
    format!(
        "the corpus could not be built with {compiler}: the host ran out of disk in {}, not a \
         corpus that will not compile. {free}, and {cost} — two arms are built there, so a host \
         needs room for both. Point TMPDIR at a filesystem with more of it and re-run, e.g. \
         `TMPDIR=$HOME/.capy/work/tmp cargo test`:\n{stderr}",
        work.display()
    )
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

/// The corpus's anti-shrink floors: one `key<TAB>value` line per count, read from
/// `compiler/corpus/floor.tsv`.
///
/// A floor is a minimum, so a case that is added never edits this table and two
/// branches that each add one edit nothing in common. A key stated twice is an
/// error — the resolved value would depend on line order, which is exactly what a
/// `merge=union` resolution of this file can produce.
fn floors(corpus: &Path) -> Vec<(String, usize)> {
    let path = corpus.join("floor.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out: Vec<(String, usize)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = n + 1;
        let (key, value) = line
            .split_once('\t')
            .unwrap_or_else(|| panic!("{}:{at}: `{line}` is not `key<TAB>value`", path.display()));
        let key = key.trim();
        let count: usize = value
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{}:{at}: `{value}` is not a count", path.display()));
        assert!(
            !out.iter().any(|(seen, _)| seen == key),
            "{}:{at}: `{key}` is stated twice, so its value depends on line order",
            path.display()
        );
        out.push((key.to_owned(), count));
    }
    out
}

/// One floor by name. A floor the table does not state fails the test rather than
/// defaulting to zero: a missing bound is a bound that passes whatever ran.
fn floor(corpus: &Path, key: &str) -> usize {
    floors(corpus)
        .into_iter()
        .find(|(name, _)| name == key)
        .unwrap_or_else(|| panic!("compiler/corpus/floor.tsv states no `{key}`"))
        .1
}

/// The rows of `refusals.tsv` as `(file, code, phrase)`.
fn refusal_rows(corpus: &Path) -> Vec<(String, String, String)> {
    let table = std::fs::read_to_string(corpus.join("refusals.tsv")).expect("the refusal table");
    table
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
        .collect()
}

/// The refusals on disk, by file name.
fn refusal_files(corpus: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(corpus.join("refusals"))
        .expect("the corpus has refusals/")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    files.sort();
    files
}

#[test]
fn every_corpus_program_prints_what_rustc_prints() {
    let corpus = repo_corpus();
    let names = programs(&corpus);
    // A floor, not an equal count: adding a program is adding its file, and the
    // floor rises in the scheduled writer rather than in the branch that grew the
    // corpus. A program that vanishes still falls below it and fails here.
    let minimum = floor(&corpus, "min_programs");
    assert!(
        names.len() >= minimum,
        "the corpus holds {} programs and the floor is {minimum}: one went missing: {names:?}",
        names.len()
    );

    let work = scratch("diff");
    let busty_target = work.join("busty");
    let rustc_target = work.join("rustc");

    let built = cargo_build(&corpus, &busty_target, &bustc());
    assert!(
        built.status.success(),
        "{}",
        build_failure(&work, "this compiler", &String::from_utf8_lossy(&built.stderr))
    );
    let reference = cargo_build(&corpus, &rustc_target, Path::new("rustc"));
    assert!(
        reference.status.success(),
        "{}",
        build_failure(&work, "rustc", &String::from_utf8_lossy(&reference.stderr))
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
        // A program that prints nothing is compared by its exit status alone —
        // `""` equals `""` whatever the construct means. The corpus is one file
        // per construct and each prints what it computed, so silence is a case
        // that pins nothing rather than a case whose print is optional.
        if their_stdout.is_empty() {
            failures.push(format!(
                "{name}: rustc's build of this program prints nothing, so nothing but the exit status compares it"
            ));
        }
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

/// Walk one refusal table and answer with a line per disagreement, each keyed to the
/// case that earned it.
///
/// Every case compiles into its own output directory, and that is what keeps the
/// answer keyed: with one shared directory a row that stopped refusing wrote its
/// object, took the `exit` branch, and left the file behind — and every row after it
/// was then reported as having written that object. One defect became sixteen lines,
/// all naming the wrong case (BUST-229), and a real regression in one of those rows
/// would have been invisible underneath. The directory is per case rather than
/// cleared per case so that no early exit can skip the clearing: attribution has to
/// survive every branch.
fn refusal_failures(corpus: &Path, tag: &str) -> Vec<String> {
    let entries = refusal_rows(corpus);
    let out = scratch(&format!("refusals-{tag}"));
    let mut failures: Vec<String> = Vec::new();
    for (file, code, phrase) in &entries {
        let source = corpus.join("refusals").join(file);
        assert!(source.exists(), "the refusal table names {file}, which is not in refusals/");
        // Named for the case, so what this row writes is only ever this row's.
        let dir = out.join(file);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory for this case");
        let output = Command::new(bustc())
            .args(["--crate-name", "refusal", "--edition=2024", "--crate-type", "bin", "--emit=link"])
            .args(["--error-format=json", "--out-dir"])
            .arg(&dir)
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
        let ours: Vec<String> = std::fs::read_dir(&dir)
            .expect("the output directory")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        if !ours.is_empty() {
            failures.push(format!("{file}: refused and still wrote {ours:?}"));
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    failures
}

#[test]
fn every_refusal_carries_its_code_and_names_what_it_met() {
    let corpus = repo_corpus();
    // A floor, not an equal count, for the same reason as the program count. What
    // keeps the table honest is the bijection in `the_refusal_table_names_every_
    // refusal_once` below: every file in `refusals/` has exactly one row naming it,
    // so a row cannot vanish with its coverage and a row cannot be stated twice.
    //
    // The floor is compared against the table **plus the retirements this tree
    // records**, because a ruler that only counts rows cannot see a row that went
    // on purpose. `scripts/check_derived.py` was taught the same thing (#1322) and
    // reads the same record with the same eligibility; without it, master's floor
    // sitting exactly on its own count leaves every branch that retires one
    // refusal under the bound, and the strictest reader of `floor.tsv` silently
    // becomes the gate. What still fails here is an unrecorded removal: a row
    // deleted with no `retirements.tsv` entry, or one whose replacement program is
    // missing, is not excused by anything.
    let minimum = floor(&corpus, "min_refusals");
    let entries = refusal_rows(&corpus);
    let retired = recorded_retirements(&corpus);
    assert!(
        entries.len() + retired >= minimum,
        "the refusal table has {} entries and {retired} recorded retirement(s), and the floor is {minimum}",
        entries.len()
    );
    let failures = refusal_failures(&corpus, "corpus");
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A case that writes when it should refuse is reported once, and only as itself.
///
/// The fixture is the shape of BUST-229: a case which compiles and writes an object
/// sits in the middle of sixteen that refuse. Under a shared output directory the
/// passing row's object was reported against every row after it — sixteen lines, all
/// naming a case that had done nothing wrong — so this asserts the count and the
/// name, not just that something failed.
#[test]
fn a_case_that_writes_when_it_should_refuse_names_only_itself() {
    let root = std::env::temp_dir()
        .join(format!("bustc-refusal-attribution-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("refusals")).expect("a fixture corpus");
    let passes = "zz_passes.rs";
    std::fs::write(root.join("refusals").join(passes), "fn main() {\n    println!(\"passes\");\n}\n")
        .expect("a case");
    let mut table = format!("{passes}\tBUSTY002\ta refusal this case does not meet\n");
    for index in 0..16 {
        let name = format!("zz_refuses_{index:02}.rs");
        std::fs::write(
            root.join("refusals").join(&name),
            "fn main() {\n    let x: i32 = \"text\";\n    println!(\"{x}\");\n}\n",
        )
        .expect("a case");
        table.push_str(&format!("{name}\tE0308\tmismatched types\n"));
    }
    std::fs::write(root.join("refusals.tsv"), table).expect("a table");
    let failures = refusal_failures(&root, "attribution");
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        failures.len(),
        1,
        "one case stopped refusing and {} lines were reported, so a defect was attributed to rows that did not earn it:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(
        failures[0].starts_with(passes),
        "the single line names a case that did not earn it: {}",
        failures[0]
    );
    assert!(
        !failures.iter().any(|line| line.contains("still wrote")),
        "the passing case's object was blamed on the rows after it:\n{}",
        failures.join("\n")
    );
}

/// Every `E…` code in the table is rustc's, so rustc has to refuse each of those
/// constructs under that code. This is the half a self-comparison cannot check:
/// `E0580` for a `main` with the wrong return type was wrong for a round because
/// nothing asked rustc what it says.
#[test]
fn every_rustc_code_in_the_table_is_the_code_rustc_gives() {
    let corpus = repo_corpus();
    let rows: Vec<(String, String)> = refusal_rows(&corpus)
        .into_iter()
        .map(|(file, code, _)| (file, code))
        .filter(|(_, code)| code.starts_with('E'))
        .collect();
    // A floor, like the other counts: a row downgraded from an `E…` code to ours
    // slips past a minimum, and the rustc half of that row then verifies nothing.
    let minimum = floor(&corpus, "min_rustc_rows");
    assert!(
        rows.len() >= minimum,
        "the table has {} rows carrying a rustc code and the floor is {minimum}",
        rows.len()
    );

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
fn the_refusal_table_names_every_refusal_once() {
    let corpus = repo_corpus();
    let entries = refusal_rows(&corpus);
    let mut seen: Vec<&str> = Vec::new();
    for (file, _, _) in &entries {
        assert!(!seen.contains(&file.as_str()), "refusals.tsv names {file} twice");
        seen.push(file);
    }
    let missing: Vec<&str> = seen
        .iter()
        .copied()
        .filter(|file| !corpus.join("refusals").join(file).is_file())
        .collect();
    assert!(missing.is_empty(), "refusals.tsv names files that are not in refusals/: {missing:?}");
    // The other direction, and the reason this table is `merge=union`: a row that
    // disappears takes its file's coverage with it and nothing else notices.
    let unrowed: Vec<String> =
        refusal_files(&corpus).into_iter().filter(|file| !seen.contains(&file.as_str())).collect();
    assert!(
        unrowed.is_empty(),
        "these files are in refusals/ and no row in refusals.tsv asserts them, so nothing checks what they \
         refuse: {unrowed:?}"
    );
}

/// `programs.tsv` states one row per program, and this test is what holds it there.
///
/// The rows live in their own file because `merge=union` — which is what lets two
/// branches that each add a program merge without a person — cannot tell a table row
/// from a sentence. The page's table is rendered from this file by
/// `scripts/compiler_corpus.py`, and the page itself holds the prose, which merges as
/// text.
#[test]
fn programs_tsv_names_every_program_once() {
    let corpus = repo_corpus();
    let table = std::fs::read_to_string(corpus.join("programs.tsv")).expect("the program table");
    let rowed: Vec<String> = table
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(|line| line.split('\t').next().unwrap_or_default().trim().to_owned())
        .collect();
    let mut seen: Vec<&str> = Vec::new();
    for name in &rowed {
        assert!(!seen.contains(&name.as_str()),
                "programs.tsv states {name} twice, which is a merge that kept both sides of one edit");
        seen.push(name);
    }
    let programs = programs(&corpus);
    let unrowed: Vec<&String> = programs.iter().filter(|name| !seen.contains(&name.as_str())).collect();
    assert!(
        unrowed.is_empty(),
        "these programs are in src/bin and have no row in programs.tsv, so nothing says what they pin: \
         {unrowed:?}"
    );
    let missing: Vec<&str> =
        seen.iter().copied().filter(|name| !programs.iter().any(|program| program == name)).collect();
    assert!(missing.is_empty(), "programs.tsv states programs that are not in src/bin: {missing:?}");
}

#[test]
fn the_corpus_page_publishes_no_program_count() {
    // A count in the prose is a second copy of a number the directory already
    // holds, and it moves in every branch that adds a program — which is one
    // line of every such branch's diff, and the line two branches both write.
    // The page tabulates the programs; how many there are is the directory.
    let corpus = repo_corpus();
    let page = std::fs::read_to_string(corpus.join("README.md")).expect("the corpus page").to_lowercase();
    // Ten and up, because that is where a claim about the corpus lives — the page
    // has never held fewer. A count below ten in this page's prose counts something
    // inside one program ("two programs in one block", of the `[[bin]]` table this
    // file explains), and forbidding those words would forbid the explanation.
    let spelled = ["ten", "eleven", "twelve", "twenty", "thirty", "forty", "fifty", "sixty",
                   "seventy", "eighty", "ninety", "hundred"];
    for word in spelled {
        assert!(
            !page.contains(&format!("{word} program")),
            "the corpus page states a program count (`{word} program…`): how many programs there are is \
             what `src/bin` holds, and a copy of it moves in every branch that adds one"
        );
    }
    for (at, _) in page.match_indices(" program") {
        let before = page[..at].trim_end();
        let word: String = before.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
        assert!(
            word.is_empty(),
            "the corpus page states a program count (`{} program…`): how many programs there are is what \
             `src/bin` holds",
            word.chars().rev().collect::<String>()
        );
    }
}

/// A build that ran out of disk is the host's answer, and a compile error is not.
///
/// The corpus is built twice into one scratch directory, so a host whose `/tmp` is a
/// small tmpfs fails the second arm with `Disk quota exceeded (os error 122)` and
/// nothing in cargo's output is about the programs. The message names the disk, the
/// space that is left and what the first arm already cost; a real rustc diagnostic
/// still reads as the corpus's.
#[test]
fn a_build_that_ran_out_of_disk_names_the_host_and_not_the_corpus() {
    let work = std::env::temp_dir().join(format!("bustc-corpus-disk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("rustc").join("debug")).expect("a scratch directory");
    // The arm's own tree, at a size this test can read back: the message quotes this
    // measurement rather than a constant somebody has to keep in step with it.
    std::fs::write(work.join("rustc").join("debug").join("artifact"), vec![0u8; 3 * 1024 * 1024])
        .expect("an arm's artifact");
    let stderr = "error: could not compile `corpus` (bin \"p41_fmt_drop\"); 1 warning emitted\n\n\
                  Caused by:\n  Disk quota exceeded (os error 122)\n";
    let message = build_failure(&work, "rustc", stderr);
    let _ = std::fs::remove_dir_all(&work);

    assert!(message.contains("ran out of disk"), "{message}");
    assert!(message.contains("not a corpus that will not compile"), "{message}");
    assert!(message.contains("MB free"), "the free space is named: {message}");
    assert!(message.contains("holds 3 MB"), "the arm's own cost is measured: {message}");
    assert!(message.contains("TMPDIR"), "the host fix is named: {message}");
    assert!(message.ends_with(stderr), "cargo's output is kept verbatim: {message}");
    assert!(!message.contains("does not build with rustc"), "a disk is not a corpus defect: {message}");

    let refused = build_failure(&work, "rustc", "error[E0308]: mismatched types");
    assert!(refused.contains("the corpus does not build with rustc"), "{refused}");
    assert!(!refused.contains("ran out of disk"), "{refused}");
}
