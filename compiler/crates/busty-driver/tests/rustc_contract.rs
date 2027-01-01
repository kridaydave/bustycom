//! The drop-in `RUSTC` contract, end to end, through the interface cargo uses.
//!
//! A bespoke `bustc file.rs` proves nothing about the contract this compiler is
//! meant to fill: cargo probes the compiler, learns its artifact names, and then
//! compiles one crate with the full flag set. This test drives all three steps
//! with `RUSTC` pointing at the built binary and then **runs the executable cargo
//! hard-linked**, which is the only evidence that the slice is real.
//!
//! It needs an LLVM IR assembler (`llc` or `clang`) and a C linker (`cc`); both
//! are what the shipped build requires, so their absence fails the test rather
//! than skipping it — a check that cannot be required is not a gate.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The phases the driver's trace promises, in order. Spelled out here rather than
/// imported so the test checks the documented sequence, not the one the code
/// happens to hold.
const PHASES: [&str; 11] = [
    "parse", "expand", "lower", "resolve", "coherence", "typeck", "mir", "borrowck", "mono", "codegen", "link",
];

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-rustc-contract-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("a scratch directory");
    dir
}

fn write_crate(dir: &Path, name: &str, source: &str) {
    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[workspace]\n\n[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [[bin]]\nname = \"{name}\"\npath = \"src/main.rs\"\n"
        ),
    )
    .expect("a manifest");
    std::fs::write(dir.join("src/main.rs"), source).expect("a source file");
}

/// `cargo build` with this compiler standing where rustc stands.
fn cargo_build(dir: &Path, stamps: Option<&Path>) -> std::process::Output {
    let mut command = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()));
    command
        .arg("build")
        .arg("--offline")
        .current_dir(dir)
        .env("RUSTC", bustc())
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("RUSTC_BOOTSTRAP");
    if let Some(path) = stamps {
        command.env("BUSTY_PHASE_STAMPS", path);
    }
    command.output().expect("cargo runs")
}

fn run(binary: &Path) -> std::process::Output {
    Command::new(binary).output().expect("the produced binary runs")
}

/// The stamps a run wrote, as `(phase, vm_hwm_kb)` pairs.
/// The phase stamps in an artifact, and only them: the `heap` array beside them
/// names a phase per boundary too, and a reader that took every `"phase"` line in
/// the file would see each boundary twice.
fn stamps(text: &str) -> Vec<(String, u64)> {
    let (stamps, _) = text.split_once("\"heap\": [").unwrap_or((text, ""));
    stamps
        .lines()
        .filter_map(|line| line.split("\"phase\": \"").nth(1))
        .map(|rest| {
            let phase = rest.split('"').next().unwrap_or("").to_owned();
            let hwm = line_field(rest, "\"vm_hwm_kb\": ");
            (phase, hwm)
        })
        .collect()
}

fn line_field(rest: &str, key: &str) -> u64 {
    rest.split(key)
        .nth(1)
        .and_then(|tail| tail.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0)
}

/// Every file named `name` under `root`, depth first.
fn objects_named(root: &Path, matches: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else { return found };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(objects_named(&path, matches));
        } else if path.file_name().map(|n| matches(&n.to_string_lossy())).unwrap_or(false) {
            found.push(path);
        }
    }
    found
}

/// The requirement, in one test: `RUSTC=<bustc> cargo build` produces a working
/// executable, and the executable prints what the program prints.
#[test]
fn hello_compiles_through_cargo_with_rustc_pointing_at_bustc_and_runs() {
    let dir = scratch("hello");
    write_crate(&dir, "hello", "fn main() { println!(\"hello\"); }\n");
    let stamp_path = dir.join("stamps.json");

    let build = cargo_build(&dir, Some(&stamp_path));
    assert!(
        build.status.success(),
        "cargo build failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    // Cargo's artifact is the real one: a hard link of what the driver wrote.
    let binary = dir.join("target/debug/hello");
    assert!(binary.exists(), "cargo's own binary is at {}", binary.display());
    let executed = run(&binary);
    assert_eq!(executed.status.code(), Some(0), "the program exits 0");
    assert_eq!(String::from_utf8_lossy(&executed.stdout), "hello\n", "and prints what it prints");

    // And cargo's directory is left holding what cargo asked for: this compiler's
    // per-item objects are its own scratch, written into a directory of its own
    // under the temp directory and removed when the build ends, so none of them
    // stays under cargo's `target/`. rustc names a crate's CGUs
    // `hello-<hash>.<n>.rcgu.o` and keeps them only when asked to; an object named
    // for this crate's stem appearing here is a compile that stopped at the
    // artifact and left its scratch behind. Where cargo puts artifacts depends on
    // its version and profile (`deps/` here, `build/<pkg>/<hash>/out/` on a runner
    // with CARGO_INCREMENTAL=0), so the search is for the shape, not a path.
    let objects =
        objects_named(&dir.join("target"), &|name: &str| name.starts_with("hello-") && name.ends_with(".o"));
    assert_eq!(objects, Vec::<PathBuf>::new(), "a build left its object scratch under cargo's target: {objects:?}");

    // The stamps: every phase once, in the documented order, each a reading.
    let text = std::fs::read_to_string(&stamp_path).expect("the run wrote its phase stamps");
    let read: Vec<(String, u64)> = stamps(&text);
    let order: Vec<String> = read.iter().map(|(phase, _)| phase.clone()).collect();
    assert_eq!(order, PHASES.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>(), "stamped in the documented order");
    for (phase, hwm) in &read {
        assert!(*hwm > 0, "{phase} reported no peak resident set");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// A construct the slice does not implement is a **coded** refusal through the
/// same interface — not a panic, not silence, and no artifact.
#[test]
fn an_unsupported_construct_is_a_coded_refusal_through_cargo() {
    let dir = scratch("refusal");
    // One construct above this compiler's surface: an empty array literal with no
    // type anywhere has no element to give a slot, so the literal is the construct
    // the refusal has to name. (A range as a value and a tuple pattern used to be
    // that construct, and so did the *annotated* empty literal; all three are
    // implemented now, and this one is what rustc's own `E0282` leaves above this
    // build's surface.)
    write_crate(
        &dir,
        "refusal",
        "fn main() {\n    let empty = &[];\n    println!(\"{}\", empty.len());\n}\n",
    );

    let build = cargo_build(&dir, None);
    let stderr = String::from_utf8_lossy(&build.stderr);
    assert!(!build.status.success(), "a refused crate must not build\n{stderr}");
    assert!(stderr.contains("BUSTY002"), "the refusal carries its code; cargo prints it as error[BUSTY002]:\n{stderr}");
    assert!(
        stderr.contains("an empty array literal"),
        "the refusal names the construct it met, not a generic message:\n{stderr}"
    );
    assert!(!dir.join("target/debug/refusal").exists(), "a refused crate produces no executable");
    assert!(!stderr.contains("panicked"), "a refusal is a diagnostic, never a panic:\n{stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// `unwrap_or_default` on a payload whose `Default` is a body this build cannot
/// run is a coded refusal that names the payload type. A struct with no `Default`
/// impl at all is the same wall from the other side, and the two are now one
/// report: this build asks for the payload's `Default` the way rustc does and
/// answers rustc's own `E0277` naming the type and the trait, so a reader gets
/// the missing bound rather than a build-specific code for a rule both compilers
/// share. Either way the value must not be invented.
#[test]
fn unwrap_or_default_names_the_payload_it_cannot_default() {
    let dir = scratch("no-default-payload");
    write_crate(
        &dir,
        "no_default",
        "struct Count {\n    n: i32,\n}\n\nfn main() {\n    let o: Option<Count> = None;\n    println!(\"{}\", o.unwrap_or_default().n);\n}\n",
    );

    let build = cargo_build(&dir, None);
    let stderr = String::from_utf8_lossy(&build.stderr);
    assert!(!build.status.success(), "a refused crate must not build\n{stderr}");
    assert!(stderr.contains("E0277"), "the refusal carries rustc's code for a missing bound:\n{stderr}");
    assert!(
        stderr.contains("Count") && stderr.contains("Default"),
        "the refusal names the payload type and the trait it is missing:\n{stderr}"
    );
    assert!(!stderr.contains("panicked"), "a refusal is a diagnostic, never a panic:\n{stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A bad argument is a coded refusal in the requested format, on stderr, with
/// rustc's exit status — not a bare line a build system cannot classify.
#[test]
fn a_bad_argument_is_a_coded_refusal() {
    let dir = scratch("badflag");
    std::fs::write(dir.join("main.rs"), "fn main() {}\n").expect("a source file");

    for format in ["human", "json"] {
        let out = Command::new(bustc())
            .current_dir(&dir)
            .args(["--error-format", format, "-Zunpretty=hir", "main.rs"])
            .output()
            .expect("bustc runs");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "rustc's status for a refused argument\n{stderr}");
        assert!(stderr.contains("BUSTY002"), "the refusal carries its code in {format}: {stderr}");
        assert!(stderr.contains("-Z"), "and names the flag: {stderr}");
        if format == "json" {
            assert!(stderr.contains("\"code\":{\"code\":\"BUSTY002\""), "a JSON refusal is a JSON object: {stderr}");
        } else {
            assert!(!stderr.contains('{'), "a human refusal carries no JSON object: {stderr}");
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// `--out-dir` names a directory that does not exist yet, for the build that puts
/// an object in it. rustc creates it and links; the create used to run after the
/// first object was written, so a link build failed on a directory it was about to
/// create while `--emit=metadata` worked — the ordering a metadata-only test misses.
#[test]
fn a_fresh_out_dir_is_created_before_the_first_object_is_written() {
    let dir = scratch("fresh-out-dir");
    std::fs::write(dir.join("b.rs"), "fn main() { println!(\"hello\"); }\n").expect("a source file");

    let status = Command::new(bustc())
        .current_dir(&dir)
        .args([
            "--crate-name",
            "fresh",
            "--edition=2024",
            "--crate-type",
            "bin",
            "--emit=link",
            "--out-dir",
            "nested/fresh",
            "b.rs",
        ])
        .output()
        .expect("bustc runs");
    assert_eq!(
        status.status.code(),
        Some(0),
        "stderr:\n{}",
        String::from_utf8_lossy(&status.stderr)
    );
    let executed = run(&dir.join("nested/fresh/fresh"));
    assert_eq!(String::from_utf8_lossy(&executed.stdout), "hello\n");

    let _ = std::fs::remove_dir_all(&dir);
}

/// What a failed `cargo build` shows is the JSON object's `rendered`: it has to
/// name the place, and the summary line has to be an object of the same stream
/// rather than a bare line of text underneath it.
#[test]
fn a_refusal_in_json_carries_its_location_and_an_object_summary() {
    let dir = scratch("json-location");
    // `let x = 1;` was the refusal this test used to write, and the language core
    // compiles it; `struct S;` and `static mut X: i32 = 0;` went the same way as
    // bodies' items and mutable statics landed. A `static` initialised by a call
    // is refused by rustc too (E0015), so the example cannot expire into a
    // legal program: the test keeps testing the stream rather than the language.
    std::fs::write(dir.join("bad.rs"), "fn make() -> i32 { 0 }\nfn main() {\n    static X: i32 = make();\n}\n")
        .expect("a source file");

    let output = Command::new(bustc())
        .current_dir(&dir)
        .args([
            "--crate-name",
            "bad",
            "--edition=2024",
            "--crate-type",
            "bin",
            "--emit=link",
            "--error-format=json",
            "bad.rs",
        ])
        .output()
        .expect("bustc runs");
    assert_eq!(output.status.code(), Some(1));
    // rustc writes this stream to stderr, and so does this.
    let text = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    // Every line of the stream is one object, warnings included: a build that asks
    // for overflow checks warns, and that warning is an object like the rest.
    for line in &lines {
        assert!(line.starts_with('{') && line.ends_with('}'), "not a JSON object: {line}");
    }
    let refusal = lines
        .iter()
        .find(|line| line.contains("\"level\":\"error\"") && !line.contains("aborting"))
        .unwrap_or_else(|| panic!("no refusal in the stream:\n{text}"));
    assert!(refusal.contains("\"rendered\":\"error[BUSTY002]"), "the rendered text is gone: {refusal}");
    assert!(refusal.contains("bad.rs:3:5"), "the rendered text has no location: {refusal}");
    let summary = lines
        .iter()
        .find(|line| line.contains("\"message\":\"aborting due to 1 previous error(s)\""))
        .unwrap_or_else(|| panic!("no summary in the stream:\n{text}"));
    assert!(summary.starts_with('{'), "{summary}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// `-o` names the artifact rustc was asked for. For an object-only build that is
/// the object, and beside a link it also names the dep-info — while an object-only
/// build used to write `{stem}.0.o` under `--out-dir` and leave the requested file
/// unwritten.
#[test]
fn dash_o_names_the_object_and_the_dep_info() {
    let dir = scratch("dash-o");
    std::fs::write(dir.join("o.rs"), "fn main() { println!(\"hi\"); }\n").expect("a source file");

    let object = Command::new(bustc())
        .current_dir(&dir)
        .args([
            "--crate-name", "o", "--edition=2024", "--crate-type", "bin", "--emit=obj", "-o", "named.o", "o.rs",
        ])
        .output()
        .expect("bustc runs");
    assert_eq!(object.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&object.stderr));
    assert!(dir.join("named.o").is_file(), "`-o named.o` wrote no such object");

    std::fs::create_dir_all(dir.join("sub")).expect("a subdirectory");
    let linked = Command::new(bustc())
        .current_dir(&dir)
        .args([
            "--crate-name", "o2", "--edition=2024", "--crate-type", "bin", "--emit=link,dep-info", "-o", "sub/y", "o.rs",
        ])
        .output()
        .expect("bustc runs");
    assert_eq!(linked.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&linked.stderr));
    let dep = std::fs::read_to_string(dir.join("sub/y.d")).expect("a dep-info beside `-o`");
    assert!(dep.starts_with("sub/y: "), "the dep-info does not name the artifact it was written for: {dep}");
    assert!(dir.join("sub/y").is_file());

    let _ = std::fs::remove_dir_all(&dir);
}

/// `--emit=obj -o` names one object for the crate, and this compiler's objects
/// are one per item: every item has to reach that one file. It used to write
/// each item's object to the same path, so the file carried only the last
/// item's symbols and a link of it was missing every other item's code.
///
/// The comparison is the symbol sets, not the bytes: the compilers mangle
/// differently, and rustc monomorphises `std` into the object where this build
/// links an archive, so the two files can never be equal. What both must do is
/// answer with a symbol for each item of the source, and the object must link.
#[test]
fn dash_o_over_a_multi_item_crate_holds_every_item_like_rustc() {
    let dir = scratch("dash-o-many");
    let source = "fn alpha() -> u64 { 1 }\n\
                  fn beta() -> u64 { 2 }\n\
                  fn gamma() -> u64 { 3 }\n\n\
                  fn main() {\n    let sum = alpha() + beta() + gamma();\n    let _ = sum;\n}\n";
    std::fs::write(dir.join("m.rs"), source).expect("a source file");

    // rustc's answer to the same command: one object, an item in it each.
    let rustc_object = Command::new("rustc")
        .current_dir(&dir)
        .args(["--crate-name", "m", "--edition=2024", "--emit=obj", "-o", "rustc.o", "m.rs"])
        .output()
        .expect("rustc runs");
    assert_eq!(
        rustc_object.status.code(),
        Some(0),
        "stderr:\n{}",
        String::from_utf8_lossy(&rustc_object.stderr)
    );
    let rustc_symbols = defined_functions(&dir.join("rustc.o"));
    for item in ["alpha", "beta", "gamma"] {
        assert!(
            rustc_symbols.iter().any(|sym| sym.contains(item)),
            "rustc's one object has no `{item}`: {rustc_symbols:?}"
        );
    }

    let merged = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "m", "--edition=2024", "--emit=obj", "-o", "named.o", "m.rs"])
        .output()
        .expect("bustc runs");
    assert_eq!(merged.status.code(), Some(0), "stderr:\n{}", String::from_utf8_lossy(&merged.stderr));
    let named = dir.join("named.o");
    assert!(named.is_file(), "`-o named.o` wrote no such object");

    // One defined function per item beside the entry point. Before the merge the
    // same command left exactly one, the last item's — the defect this pins.
    let symbols = defined_functions(&named);
    assert_eq!(
        symbols.iter().filter(|sym| sym.as_str() == "main").count(),
        1,
        "the entry point is in the one object: {symbols:?}"
    );
    assert_eq!(
        symbols.iter().filter(|sym| sym.starts_with("busty_m_")).count(),
        3,
        "one defined function per item beside `main`: {symbols:?}"
    );

    // The object is whole: every call `main` makes resolves inside it.
    let exe = dir.join("prog");
    let linked = Command::new("cc").current_dir(&dir).arg("named.o").arg("-o").arg(&exe).arg("-lm").output();
    let linked = linked.expect("cc runs");
    assert!(
        linked.status.success(),
        "the merged object does not link: {}",
        String::from_utf8_lossy(&linked.stderr)
    );
    assert_eq!(Command::new(&exe).status().expect("the program runs").code(), Some(0));

    // The per-item objects it was merged from are scratch, not artifacts.
    let leftovers: Vec<String> = std::fs::read_dir(&dir)
        .expect("the scratch directory lists")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".busty-one-object-"))
        .collect();
    assert!(leftovers.is_empty(), "the merge left its inputs behind: {leftovers:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// The defined functions of an object, by `nm`, which is how a reader checks what
/// a compiler put in one. `T` is `.text`, `t` is a local one.
fn defined_functions(object: &Path) -> Vec<String> {
    let output = Command::new("nm").arg("--defined-only").arg(object).output().expect("nm runs");
    assert!(output.status.success(), "nm refused {}: {}", object.display(), String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            // `nm` prints `<value> <kind> <name>`; a name of `.text` is the
            // section symbol, which is a place rather than a function.
            let mut fields = line.split_whitespace();
            let _value = fields.next()?;
            match fields.next()? {
                "T" | "t" => fields.next().map(str::to_owned),
                _ => None,
            }
        })
        .filter(|name| !name.starts_with('.'))
        .collect()
}

/// Two functions of one name is rustc's `E0428`, and the body lists it among the
/// refusals this build names: nothing tested the claim until the round-7 review
/// went looking for the code.
#[test]
fn two_functions_of_one_name_are_refused_with_e0428() {
    let dir = scratch("duplicate");
    std::fs::write(dir.join("d.rs"), "fn main() { println!(\"a\"); }\nfn main() { println!(\"b\"); }\n")
        .expect("a source file");

    let output = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "d", "--edition=2024", "--crate-type", "bin", "--emit=link", "--error-format=json", "d.rs"])
        .output()
        .expect("bustc runs");
    assert_eq!(output.status.code(), Some(1), "a duplicate definition built");
    assert!(String::from_utf8_lossy(&output.stderr).contains("\"code\":\"E0428\""), "no E0428 in the refusal");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A span is a byte range, and `proc_macro2` counts its columns in characters: a
/// line with non-ASCII text before the token used to publish a `byte_start` one
/// short per multi-byte character, which is a location that opens on the wrong
/// text.
#[test]
fn a_span_after_non_ascii_text_is_a_byte_offset() {
    let dir = scratch("utf8-span");
    // A statement this build refuses, after the multi-byte text: a `static`
    // initialised by a non-`const fn` call, which rustc refuses too (E0015) and
    // which cannot become legal the way `let x = 1;` and `static mut` did.
    let source = "fn make() -> i32 { 0 }\nfn main() { println!(\"café\"); static X: i32 = make(); }\n";
    std::fs::write(dir.join("u.rs"), source).expect("a source file");
    let expected = source.rfind("static").expect("the refused statement");

    let output = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "u", "--edition=2024", "--crate-type", "bin", "--emit=link", "--error-format=json", "u.rs"])
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let first = stderr
        .lines()
        .find(|line| line.contains("\"level\":\"error\""))
        .unwrap_or_else(|| panic!("no diagnostic in the stream:\n{stderr}"))
        .to_owned();
    let at = first.find("\"byte_start\":").expect("a span") + "\"byte_start\":".len();
    let printed: u32 = first[at..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().expect("a number");
    assert_eq!(printed as usize, expected, "byte_start is not a byte offset: {first}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// The constant folder's three refusals are rustc's lints, so their levels are
/// honoured the way rustc honours them: `-A` builds, `-W` warns and builds, and
/// the default denies. A build system that passes `-A arithmetic_overflow` for an
/// older toolchain must not get a hard error from this one.
#[test]
fn a_constant_overflow_follows_its_lint_level() {
    let dir = scratch("lint-levels");
    std::fs::write(dir.join("over.rs"), "fn main() {\n    let a: i8 = 100;\n    let b: i8 = 100;\n    println!(\"{}\", a + b);\n}\n")
        .expect("a source file");
    let build = |flag: &str| {
        Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", "over", "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg("over")
            .args(flag.split_whitespace())
            .arg("over.rs")
            .output()
            .expect("bustc runs")
    };

    let denied = build("-Aallow_unused");
    let denied_text = String::from_utf8_lossy(&denied.stderr);
    assert_eq!(denied.status.code(), Some(1), "the default is deny: {denied_text}");
    assert!(denied_text.contains("error[BUSTY003]"), "{denied_text}");

    let allowed = build("-Aarithmetic_overflow");
    assert_eq!(
        allowed.status.code(),
        Some(0),
        "`-A arithmetic_overflow` must build:\n{}",
        String::from_utf8_lossy(&allowed.stderr)
    );

    let warned = build("-Warithmetic_overflow");
    let warned_text = String::from_utf8_lossy(&warned.stderr);
    assert_eq!(warned.status.code(), Some(0), "`-W` builds too: {warned_text}");
    assert!(warned_text.contains("warning[BUSTY003]"), "{warned_text}");

    // `--cap-lints` is a cap applied after every other flag, and `-F` cannot be
    // lowered again, which are rustc's two rules for the same surface.
    let capped = build("--cap-lints=allow");
    assert_eq!(capped.status.code(), Some(0), "`--cap-lints=allow` must build");
    let forbidden = build("-Farithmetic_overflow");
    assert_eq!(forbidden.status.code(), Some(1), "`-F` keeps the refusal");
    // The cap is applied after every flag and lowers a `-F` too, which is rustc's
    // rule: `-F arithmetic_overflow --cap-lints allow` is a clean build there.
    let capped_forbid = build("-Farithmetic_overflow --cap-lints=allow");
    assert_eq!(capped_forbid.status.code(), Some(0), "the cap lowers `-F`");
    // `forbid` is a cap value rustc accepts, and as a cap it lowers nothing.
    let capped_at_forbid = build("-Farithmetic_overflow --cap-lints=forbid");
    assert_eq!(capped_at_forbid.status.code(), Some(1), "`--cap-lints forbid` caps nothing");

    let _ = std::fs::remove_dir_all(&dir);
}

/// The invocation `docs/busty-compiler-architecture.md` §12 quotes, verbatim: the
/// driver's own argv path, `cc` linking an object this compiler emitted.
#[test]
fn the_slice_invocation_from_the_architecture_document_compiles_and_runs() {
    let dir = scratch("argv");
    std::fs::write(dir.join("main.rs"), "fn main() { println!(\"hello\"); }\n").expect("a source file");

    let status = Command::new(bustc())
        .current_dir(&dir)
        .args([
            "--crate-name",
            "hello",
            "--edition=2024",
            "--crate-type",
            "bin",
            "--emit=link",
            "-C",
            "extra-filename=-1",
            "-o",
            "hello",
            "main.rs",
        ])
        .output()
        .expect("bustc runs");
    assert_eq!(
        status.status.code(),
        Some(0),
        "stderr:\n{}",
        String::from_utf8_lossy(&status.stderr)
    );

    let executed = run(&dir.join("hello"));
    assert_eq!(executed.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&executed.stdout), "hello\n");

    let _ = std::fs::remove_dir_all(&dir);
}

/// What counts as reachable, checked the way rustc's own folding lints check it:
/// code after a construct that cannot finish is not analysed, so an overflow that
/// rustc never reaches here is not refused either. Each expectation below was read
/// off a real rustc build of the same program, not off the language reference.
#[test]
fn reachability_decides_whether_a_folded_overflow_is_refused() {
    let dir = scratch("reachability");
    let build = |name: &str, source: &str| {
        std::fs::write(dir.join(format!("{name}.rs")), source).expect("a source file");
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", name, "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg(name)
            .arg(format!("{name}.rs"))
            .output()
            .expect("bustc runs");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };

    // `if true { return; }` is not `!`-typed, but the branch it takes cannot
    // finish, so nothing after it runs and rustc builds this.
    let (code, text) = build("if_true", "fn main() {\n    if true { return; }\n    let x: i8 = 100 + 100;\n    println!(\"{}\", x);\n}\n");
    assert_eq!(code, Some(0), "rustc builds this:\n{text}");
    // The same when the `if` is inside a block, whose type is `()`.
    let (code, text) = build("blocked", "fn main() {\n    { if true { return; } }\n    let x: i8 = 100 + 100;\n    println!(\"{}\", x);\n}\n");
    assert_eq!(code, Some(0), "rustc builds this:\n{text}");
    // A `break` behind a guard that folds away never runs, so the loop never ends.
    let (code, text) = build("dead_break", "fn main() {\n    loop { if false { break; } }\n    let x: i8 = 100 + 100;\n    println!(\"{}\", x);\n}\n");
    assert_eq!(code, Some(0), "rustc builds this:\n{text}");
    // A `break` that can run leaves the code after it reachable, so the overflow
    // is reached and refused — rustc refuses it too.
    let (code, text) = build("live_break", "fn main() {\n    let mut n = 0;\n    loop { if n > 2 { break; } n = n + 1; }\n    let x: i8 = 100 + 100;\n    println!(\"{}\", x);\n}\n");
    assert_eq!(code, Some(1), "the overflow is reachable: {text}");
    assert!(text.contains("error[BUSTY003]"), "{text}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A forced warning is a warning whatever comes after it, which is rustc's rule:
/// a real rustc build warns and exits 0 under `--force-warn arithmetic_overflow`
/// with `-A`, `-D`, `-F` or `--cap-lints allow` after it, so none of those may
/// lower or raise it here.
#[test]
fn a_forced_warning_survives_every_later_level() {
    let dir = scratch("force-warn");
    std::fs::write(dir.join("over.rs"), "fn main() {\n    let x: i8 = 100 + 100;\n    println!(\"{}\", x);\n}\n")
        .expect("a source file");
    for later in [
        ["-A", "arithmetic_overflow"],
        ["-D", "arithmetic_overflow"],
        ["-F", "arithmetic_overflow"],
    ] {
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", "over", "--edition=2024", "--crate-type", "bin", "--emit=link", "-o", "over"])
            .args(["--force-warn", "arithmetic_overflow"])
            .args(later)
            .arg("over.rs")
            .output()
            .expect("bustc runs");
        let text = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "after {later:?}:\n{text}");
        assert!(text.contains("warning[BUSTY003]"), "the forced warning is missing after {later:?}:\n{text}");
    }
    let capped = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "over", "--edition=2024", "--crate-type", "bin", "--emit=link", "-o", "over"])
        .args(["--force-warn=arithmetic_overflow", "--cap-lints", "allow", "over.rs"])
        .output()
        .expect("bustc runs");
    let text = String::from_utf8_lossy(&capped.stderr);
    assert_eq!(capped.status.code(), Some(0), "{text}");
    assert!(text.contains("warning[BUSTY003]"), "the cap lowered a forced warning:\n{text}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A recursion does not need a bracket: `- - - … 1` nests one level per operator,
/// and the guard has to refuse it before the parser recurses over it. Without the
/// guard this program aborted the driver with no diagnostic at all.
#[test]
fn a_bracket_free_recursion_is_refused_rather_than_aborting() {
    let dir = scratch("bracket-free");
    // A `'"'` character literal is here because it is what defeated the first
    // version of this guard: a byte scanner that treated the quote as a string
    // opener desynchronized and let the recursion through to crash the parser.
    let mut source = String::from("fn main() {\n    let q = '\"';\n    let deep: i64 = ");
    source.push_str(&"- ".repeat(20_000));
    source.push_str("1;\n    println!(\"{}\", deep);\n}\n");
    std::fs::write(dir.join("deep.rs"), source).expect("a source file");
    let output = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "deep", "--edition=2024", "--crate-type", "bin", "--emit=link", "-o", "deep"])
        .arg("--error-format=json")
        .arg("deep.rs")
        .output()
        .expect("bustc runs");
    let text = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "a refusal, not an abort:\n{text}");
    assert!(text.contains("BUSTY002"), "{text}");
    assert!(text.contains("prefix operators"), "{text}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A library's artifact is the name the probe promised. `--print file-names` is
/// what cargo builds its expectations from — `lib{stem}.rlib` for a library — so a
/// build that writes the bare stem leaves cargo waiting for a file nothing wrote:
/// the build exits 0, `target/debug/lib…rlib` never appears, and the failure
/// surfaces in whatever crate was meant to link it.
#[test]
fn a_library_lands_under_the_name_the_probe_promised() {
    let dir = scratch("rlib");
    let source = dir.join("src/lib.rs");
    let build = |text: &str| {
        std::fs::write(&source, text).expect("a source file");
        Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", "demo", "--edition=2024", "--crate-type", "lib", "--emit=link"])
            .args(["--out-dir", "out"])
            .arg("src/lib.rs")
            .output()
            .expect("bustc runs")
    };

    let probe = Command::new(bustc())
        .current_dir(&dir)
        .args(["--print=file-names", "--crate-name", "demo", "--crate-type", "lib"])
        .arg("src/lib.rs")
        .output()
        .expect("the probe runs");
    let names = String::from_utf8_lossy(&probe.stdout);
    let promised = names.lines().find(|line| line.ends_with(".rlib")).expect("the probe names an rlib").to_owned();

    let first = build("pub fn answer() -> i64 { 42 }\npub fn extra() -> i64 { 7 }\n");
    assert_eq!(first.status.code(), Some(0), "{}", String::from_utf8_lossy(&first.stderr));
    let artifact = dir.join("out").join(&promised);
    assert!(artifact.exists(), "the probe promised {promised} and the build wrote {:?}", list(&dir.join("out")));

    // The archive is this crate's objects, and a rebuild replaces it: `ar crs`
    // updates an archive that already exists, so an item that is gone would stay
    // linkable if the file were not removed first.
    let members = || {
        let listed = Command::new(std::env::var("AR").unwrap_or_else(|_| "ar".to_owned()))
            .arg("t")
            .arg(&artifact)
            .output()
            .expect("ar runs");
        assert!(listed.status.success(), "{}", String::from_utf8_lossy(&listed.stderr));
        String::from_utf8_lossy(&listed.stdout).lines().map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(members().len(), 2, "one member per item: {:?}", members());

    let second = build("pub fn answer() -> i64 { 42 }\n");
    assert_eq!(second.status.code(), Some(0), "{}", String::from_utf8_lossy(&second.stderr));
    assert_eq!(members().len(), 1, "the archive kept an item that is gone: {:?}", members());

    let _ = std::fs::remove_dir_all(&dir);
}

/// A library whose items are all macros emits no object, and rustc archives an
/// `.rlib` for it anyway: cargo hands a dependent that archive by `--extern`, so a
/// crate that compiled to nothing but a `.rmeta` is a dependency nothing can link.
/// `cfg-if 1.0.0` is the crate that found this — it compiles to zero errors here and
/// wrote no rlib at all, which cargo reads as a build that produced no artifact.
#[test]
fn a_macro_only_library_still_archives_an_rlib() {
    let dir = scratch("macro-only-rlib");
    let source = dir.join("src/lib.rs");
    std::fs::write(
        &source,
        "#[macro_export]\nmacro_rules! pick {\n    ($yes:expr) => { $yes };\n}\n",
    )
    .expect("a source file");

    let probe = Command::new(bustc())
        .current_dir(&dir)
        .args(["--print=file-names", "--crate-name", "demo", "--crate-type", "lib"])
        .arg("src/lib.rs")
        .output()
        .expect("the probe runs");

    let names = String::from_utf8_lossy(&probe.stdout);
    let promised = names.lines().find(|line| line.ends_with(".rlib")).expect("the probe names an rlib").to_owned();
    assert_eq!(promised, "libdemo.rlib", "the probe names the archive");

    let built = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "demo", "--edition=2024", "--crate-type", "lib", "--emit=link,metadata"])
        .args(["--out-dir", "out"])
        .arg("src/lib.rs")
        .output()
        .expect("bustc runs");
    assert_eq!(built.status.code(), Some(0), "{}", String::from_utf8_lossy(&built.stderr));

    let artifact = dir.join("out").join(&promised);
    assert!(artifact.exists(), "the probe promised {promised} and the build wrote {:?}", list(&dir.join("out")));
    let metadata = dir.join("out").join("libdemo.rmeta");
    assert!(metadata.exists(), "the metadata is written beside it: {:?}", list(&dir.join("out")));

    // The archive is real: `ar` reads it and there is nothing in it, because the
    // crate has no item that emits an object.
    let listed = Command::new(std::env::var("AR").unwrap_or_else(|_| "ar".to_owned()))
        .arg("t")
        .arg(&artifact)
        .output()
        .expect("ar runs");
    assert!(listed.status.success(), "{}", String::from_utf8_lossy(&listed.stderr));
    assert!(
        String::from_utf8_lossy(&listed.stdout).trim().is_empty(),
        "a macro-only crate has no object to archive: {:?}",
        String::from_utf8_lossy(&listed.stdout)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The entries of one directory, for a failure message that says what was written
/// instead of only that something is missing.
fn list(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

/// `include_bytes!` carries a file's bytes exactly, including bytes at or above
/// 0x80. The corpus pins the shape now — `conformance/corpus/macros/
/// include_bytes_binary/` ships `80 ff 41` and the gate compares what the program
/// prints — but a fold that routed the bytes through a `&str` could still corrupt a
/// byte this case does not reach. This stages a blob with `0x9f` and a `0xff` tail in
/// it outside the corpus and compares the literal values rustc prints for the same
/// file, which is the boundary the corpus case cannot state without a second blob.
#[test]
fn include_bytes_carries_high_bytes_exactly() {
    let dir = scratch("include-bytes-high");
    let blob: [u8; 7] = [0x00, 0x01, 0x02, 0x41, 0x80, 0x9f, 0xff];
    std::fs::write(dir.join("blob.bin"), blob).expect("the blob");
    std::fs::write(
        dir.join("bb.rs"),
        "fn main() {\n    let blob = include_bytes!(\"blob.bin\");\n    println!(\"{}\", blob.len());\n    println!(\"{} {} {} {}\", blob[3], blob[4], blob[5], blob[6]);\n}\n",
    )
    .expect("a source file");
    let out = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "bb", "--edition=2024", "--crate-type", "bin", "--emit=link", "-o", "bb"])
        .arg("bb.rs")
        .output()
        .expect("bustc runs");
    assert_eq!(out.status.code(), Some(0), "bustc builds it: {}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(dir.join("bb")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n65 128 159 255\n", "the bytes are exact, 0x80/0x9f/0xff included");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same contract at the boundaries the first blob does not reach: a high byte
/// at the *last* index, a length that is not a word multiple, and a `0xc3 0x28`
/// pair that is not a UTF-8 sequence at all. A fold that round-tripped the file
/// through text would either widen the buffer (0xc3 becoming 0xc3 0x83) or
/// substitute U+FFFD's three bytes for the invalid lead; either one moves the
/// length, and a blob whose high byte sits at the end is the one where an
/// off-by-one in the literal's own length shows up as a value rather than a crash.
#[test]
fn include_bytes_carries_a_high_byte_at_the_end() {
    let dir = scratch("include-bytes-tail");
    let blob: [u8; 9] = [0xff, 0x00, 0xee, 0x41, 0x7f, 0xc3, 0x28, 0x9f, 0x81];
    std::fs::write(dir.join("tail.bin"), blob).expect("the blob");
    std::fs::write(
        dir.join("bt.rs"),
        "fn main() {\n    let blob = include_bytes!(\"tail.bin\");\n    println!(\"{}\", blob.len());\n    let mut i = 0;\n    while i < blob.len() {\n        println!(\"{}\", blob[i]);\n        i += 1;\n    }\n}\n",
    )
    .expect("a source file");
    let out = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "bt", "--edition=2024", "--crate-type", "bin", "--emit=link", "-o", "bt"])
        .arg("bt.rs")
        .output()
        .expect("bustc runs");
    assert_eq!(out.status.code(), Some(0), "bustc builds it: {}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(dir.join("bt")).output().expect("the produced binary runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "9\n255\n0\n238\n65\n127\n195\n40\n159\n129\n",
        "every byte is the file's own, the tail's 0x81 included"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `include_bytes!` and `b"…"` as *constant initialisers*: a `&[u8]` static, a
/// `&[u8; N]` static and a `const`, over a blob whose first byte is a NUL and
/// whose last is `0xff`. A reference-valued constant is read-only data, not a
/// slot in the body that read it, so the bytes have to reach the array form; a
/// C-string table would truncate at the leading NUL and a `String` table could not
/// hold `0xff` at all. The printed values are what rustc prints for the same file,
/// and the address line is the one a per-body slot gets wrong: two bodies reading
/// one static must see one address.
#[test]
fn include_bytes_initialises_a_static_and_a_const() {
    let dir = scratch("include-bytes-rodata");
    let blob: [u8; 6] = [0x00, 0xff, 0x2a, 0x41, 0x80, 0x7f];
    std::fs::write(dir.join("icon.bin"), blob).expect("the blob");
    std::fs::write(
        dir.join("bi.rs"),
        "static ICON: &[u8] = include_bytes!(\"icon.bin\");\n\
         static FIXED: &[u8; 6] = include_bytes!(\"icon.bin\");\n\
         static MARK: &[u8; 3] = b\"abc\";\n\
         const HEAD: &[u8] = include_bytes!(\"icon.bin\");\n\
         \n\
         fn first() -> usize {\n\
         \x20   ICON.as_ptr() as usize\n\
         }\n\
         \n\
         fn second() -> usize {\n\
         \x20   ICON.as_ptr() as usize\n\
         }\n\
         \n\
         fn main() {\n\
         \x20   println!(\"{} {} {} {}\", ICON.len(), FIXED.len(), HEAD.len(), MARK.len());\n\
         \x20   println!(\"{} {} {} {} {} {}\", ICON[0], ICON[1], ICON[2], ICON[5], FIXED[4], HEAD[3]);\n\
         \x20   println!(\"{} {} {}\", MARK[0], MARK[1], MARK[2]);\n\
         \x20   println!(\"{}\", (first() == second()) as i32);\n\
         }\n",
    )
    .expect("a source file");
    let out = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "bi", "--edition=2024", "--crate-type", "bin", "--emit=link", "-o", "bi"])
        .arg("bi.rs")
        .output()
        .expect("bustc runs");
    assert_eq!(out.status.code(), Some(0), "bustc builds it: {}", String::from_utf8_lossy(&out.stderr));
    let ran = Command::new(dir.join("bi")).output().expect("the produced binary runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "6 6 6 3\n0 255 42 127 128 65\n97 98 99\n1\n",
        "the constant's bytes are exact and its address is one address"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `include_str!` refuses a file that is not valid UTF-8 by name: the bytes
/// `hello` then `0xff 0xfe`. `conformance/corpus/macros/include_str_non_utf8/` pins
/// the same refusal through cargo, and a corpus case can only say "both refused" —
/// rustc's diagnostic carries no code — so the phrase is held here: the code, the
/// file it read, and the reason.
#[test]
fn include_str_refuses_non_utf8() {
    let dir = scratch("include-str-non-utf8");
    std::fs::write(dir.join("bad.txt"), b"hello\xff\xfe").expect("a non-UTF-8 file");
    std::fs::write(dir.join("bs.rs"), "fn main() {\n    let s = include_str!(\"bad.txt\");\n    println!(\"{}\", s);\n}\n")
        .expect("a source file");
    let out = Command::new(bustc())
        .current_dir(&dir)
        .args(["--crate-name", "bs", "--edition=2024", "--crate-type", "bin", "--emit=link", "-o", "bs"])
        .arg("bs.rs")
        .output()
        .expect("bustc runs");
    let text = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "a non-UTF-8 file is refused: {text}");
    assert!(text.contains("BUSTY002"), "refused by name (BUSTY002): {text}");
    assert!(text.contains("bad.txt"), "the refusal names the file it read: {text}");
    assert!(text.contains("not valid UTF-8"), "the reason names the encoding: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--emit` kinds this build does not write are refused by name, exit 1, and
/// write nothing: an artifact a build asked for and did not get is worse than a
/// build that stops. The four kinds rustc plans and this compiler does not are
/// each asked for alone and inside a comma-joined set — the set is where a
/// refusal that named the whole spec instead of the offending kind hid.
#[test]
fn emit_kinds_this_build_does_not_produce_are_refused_by_name() {
    let dir = scratch("emit-kinds");
    let source = dir.join("e.rs");
    std::fs::write(&source, "fn main() {\n    println!(\"ok\");\n}\n").expect("a source file");
    let asked = [
        ("--emit=asm", "asm"),
        ("--emit=llvm-ir", "llvm-ir"),
        ("--emit=llvm-bc", "llvm-bc"),
        ("--emit=link,llvm-ir", "llvm-ir"),
        ("--emit=", ""),
    ];
    for (index, (flag, kind)) in asked.iter().enumerate() {
        let out_dir = dir.join(format!("case-{index}"));
        std::fs::create_dir_all(&out_dir).expect("a per-case scratch directory");
        let out = Command::new(bustc())
            .args(["--crate-name", "e", "--edition=2024", "--crate-type", "bin", flag])
            .args(["--error-format=json", "--out-dir"])
            .arg(&out_dir)
            .arg(&source)
            .output()
            .expect("bustc runs");
        let text = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{flag} exits 1: {text}");
        assert!(text.contains("\"code\":{\"code\":\"BUSTY002\""), "{flag}: refused by code: {text}");
        let named = if kind.is_empty() {
            "unknown emit kind: ``".to_owned()
        } else {
            format!("`--emit={kind}`")
        };
        assert!(text.contains(&named), "{flag} names the kind it cannot produce: {text}");
        let wrote: Vec<String> = std::fs::read_dir(&out_dir)
            .expect("the scratch directory reads")
            .map(|entry| entry.expect("a directory entry").file_name().to_string_lossy().into_owned())
            .collect();
        assert!(wrote.is_empty(), "{flag} wrote {wrote:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A call's result is unified with the caller's expectation **before** its arguments
/// are checked, which is rustc's order and the only one that settles a parameter the
/// arguments cannot name.
///
/// Measured on rustc 1.99: `let s: String = id("x".into())` builds, because the
/// `String` on the left reaches `id`'s `T` and so reaches the argument. Reading the
/// arguments first checks `"x".into()` against an open variable and refuses it with
/// E0599 — a refusal of a program rustc builds. The mismatch a *wrong* expectation
/// makes is still rustc's E0308 at the binding.
#[test]
fn a_callers_expectation_settles_the_callee_parameter() {
    let dir = scratch("into-hint");
    let build = |name: &str, source: &str| {
        std::fs::write(dir.join(format!("{name}.rs")), source).expect("a source file");
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", name, "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg(name)
            .arg(format!("{name}.rs"))
            .output()
            .expect("bustc runs");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };

    let (code, text) = build(
        "identity",
        "fn id<T>(value: T) -> T {\n    value\n}\n\nfn main() {\n    let text: String = id(\"x\".into());\n    println!(\"[{}]\", text);\n}\n",
    );
    assert_eq!(code, Some(0), "rustc builds `id(\"x\".into())` at a `String`: {text}");
    let ran = Command::new(dir.join("identity")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "[x]\n");

    // The same through a bounded parameter, a struct field, an `Option` payload and a
    // `Result` payload: one rule, five positions.
    let (code, text) = build(
        "positions",
        "fn wide<T: From<u8>>(value: T) -> T {\n    value\n}\n\nstruct Wrap {\n    value: u16,\n}\n\nfn main() {\n    let n: u16 = wide(1u8.into());\n    let w = Wrap { value: 1u8.into() };\n    let o: Option<u16> = Some(1u8.into());\n    let r: Result<(), String> = Err(\"bad\".into());\n    println!(\"{} {} {} {}\", n, w.value, o.is_some(), r.is_err());\n}\n",
    );
    assert_eq!(code, Some(0), "every position settles from its own expectation: {text}");
    let ran = Command::new(dir.join("positions")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1 1 true true\n");

    // A wrong expectation is still reported where the program wrote it.
    let (code, text) = build("mismatch", "fn id<T>(value: T) -> T {\n    value\n}\n\nfn main() {\n    let text: String = id(1u8);\n    println!(\"{}\", text);\n}\n");
    assert_eq!(code, Some(1), "a `u8` where a `String` is expected is refused: {text}");
    assert!(text.contains("E0308"), "with rustc's code: {text}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A function body may open with inner attributes. rustc takes them at the start of
/// a body (and of a statement-position block) and refuses one anywhere else, so the
/// attribute is read there and reported — not silently dropped, and not a parse
/// failure: a doc fence that opens with `#![allow(unused_variables)]` is a fence
/// rustdoc runs, and the wrapper it runs in is exactly this body.
#[test]
fn a_body_inner_attribute_builds_and_any_other_place_is_still_refused() {
    let dir = scratch("block-attr");
    let build = |name: &str, source: &str| {
        std::fs::write(dir.join(format!("{name}.rs")), source).expect("a source file");
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", name, "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg(name)
            .arg(format!("{name}.rs"))
            .output()
            .expect("bustc runs");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };

    let (code, text) = build("body_attr", "fn main() {\n    #![allow(unused_variables)]\n    let unread = 1;\n    println!(\"{}\", unread);\n}\n");
    assert_eq!(code, Some(0), "rustc builds this: {text}");
    assert!(
        text.contains("the `#![allow]` in a block is accepted and not emitted"),
        "the attribute is reported rather than dropped: {text}"
    );

    // Not at the start of a body: rustc's "an inner attribute is not permitted in
    // this context", which this build leaves to the parser.
    let (code, text) = build("late_attr", "fn main() {\n    let x = 1;\n    #![allow(unused_variables)]\n    println!(\"{}\", x);\n}\n");
    assert_eq!(code, Some(1), "a misplaced attribute is refused: {text}");

    // An attribute that decides what the code means is refused by name: at block
    // scope rustc's `#![cfg(..)]` removes the enclosing item, and a build that
    // accepted it would compile a function the program does not have.
    let (code, text) = build("cfg_attr", "fn main() {\n    #![cfg(feature = \"x\")]\n    println!(\"hi\");\n}\n");
    assert_eq!(code, Some(1), "a meaning-deciding attribute is refused: {text}");
    assert!(text.contains("the `#![cfg]` in a block is not implemented"), "{text}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// `&[3, 9, 4]` where a `&[i64]` is wanted: rustc gives the literal a temporary, borrows
/// it, and the view of that slot is the slice. The length is the observable, in each
/// position the shape is written in — and an array whose elements own heap memory takes
/// the same slot, released at the end of the statement that built it.
#[test]
fn an_array_literal_borrowed_where_a_slice_is_wanted() {
    let dir = scratch("array-slice");
    let build = |name: &str, source: &str| {
        std::fs::write(dir.join(format!("{name}.rs")), source).expect("a source file");
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", name, "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg(name)
            .arg(format!("{name}.rs"))
            .output()
            .expect("bustc runs");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };

    let (code, text) = build(
        "positions",
        "fn count(values: &[i64]) -> usize {\n    values.len()\n}\n\nfn main() {\n    let bound: &[i64] = &[3, 9, 4];\n    let filled: &[i64] = &[7; 3];\n    let reals: &[f64] = &[1.5, 2.5];\n    println!(\"{} {} {} {}\", count(&[3, 9, 4]), bound.len(), filled.len(), reals.len());\n}\n",
    );
    assert_eq!(code, Some(0), "an array literal borrowed at a slice builds: {text}");
    let ran = Command::new(dir.join("positions")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3 3 3 2\n");

    // A struct that owns nothing is admitted: the question is ownership, not shape.
    let (code, text) = build(
        "inert",
        "struct P {\n    v: u8,\n}\n\nfn count(values: &[P]) -> usize {\n    values.len()\n}\n\nfn main() {\n    println!(\"{}\", count(&[P { v: 7 }]));\n}\n",
    );
    assert_eq!(code, Some(0), "an array of inert structs builds: {text}");
    let ran = Command::new(dir.join("inert")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1\n");

    // The same slot for a container of a heap value: the slot is released at the end
    // of the statement, so the container's own glue runs over the elements — the rows
    // ask the container shapes, because a predicate that lists them is a predicate
    // that misses the next one.
    for (name, source) in [
        (
            "owning_struct",
            "struct S {\n    v: String,\n}\n\nfn count(values: &[S]) -> usize {\n    values.len()\n}\n\nfn main() {\n    println!(\"{}\", count(&[S { v: String::from(\"a\") }]));\n}\n",
        ),
        (
            "owning_tuple",
            "fn count(values: &[(String, u8)]) -> usize {\n    values.len()\n}\n\nfn main() {\n    println!(\"{}\", count(&[(String::from(\"a\"), 1u8)]));\n}\n",
        ),
        (
            "owning_box",
            "fn count(values: &[Box<u8>]) -> usize {\n    values.len()\n}\n\nfn main() {\n    println!(\"{}\", count(&[Box::new(1u8)]));\n}\n",
        ),
    ] {
        let (code, text) = build(name, source);
        assert_eq!(code, Some(0), "an array of owning elements builds ({name}): {text}");
        let ran = Command::new(dir.join(name)).output().expect("the produced binary runs");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "1\n");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// A vector whose length is read where it was written: the receiver is a value, not a
/// place, and the statement that built it releases it. The leak is the point — an
/// unreleased buffer is what `vec![1, 2].len()` loses when only the length is taken —
/// so the test reads the length, an emptiness and a bound copy, and leaves the
/// allocation proof to `scripts/experiments`' valgrind battery.
#[test]
fn a_vector_temporary_answers_its_length() {
    let dir = scratch("vec-temp-len");
    let build = |name: &str, source: &str| {
        std::fs::write(dir.join(format!("{name}.rs")), source).expect("a source file");
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", name, "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg(name)
            .arg(format!("{name}.rs"))
            .output()
            .expect("bustc runs");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };

    let (code, text) = build(
        "lengths",
        "fn counted(n: i64) -> i64 {\n    println!(\"counted {}\", n);\n    n\n}\n\nfn main() {\n    assert_eq!(vec![1, 2].len(), 2);\n    let bound = vec![1, 2].len();\n    let nested = { vec![1, 2, 3].len() };\n    println!(\"{} {} {} {}\", bound, nested, vec![9].is_empty(), vec![counted(4), counted(5)].len());\n}\n",
    );
    assert_eq!(code, Some(0), "a vector temporary answers its length: {text}");
    let ran = Command::new(dir.join("lengths")).output().expect("the produced binary runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "counted 4\ncounted 5\n2 3 false 2\n",
        "the elements are built in source order and once"
    );

    // The index of the same temporary is the unit that follows this one, and it builds
    // there: the row moved rather than disappeared, so what is asserted here is the
    // element, in `an_index_of_a_temporary_reads_the_element_and_releases_it`.
    let (code, text) = build("indexed", "fn main() {\n    println!(\"{}\", vec![10, 20, 30][1]);\n}\n");
    assert_eq!(code, Some(0), "an index into a temporary builds: {text}");
    let ran = Command::new(dir.join("indexed")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "20\n");

    let _ = std::fs::remove_dir_all(&dir);
}

/// An index on a value the statement built: `vec![10, 20, 30][1]` and `[10, 20, 30][1]`
/// take a temporary place for the statement's length, and the statement releases it. The
/// element an owning sequence holds is still refused — this read copies it, and rustc
/// agrees (E0507) — so the battery keeps that row beside the two that build.
#[test]
fn an_index_of_a_temporary_reads_the_element_and_releases_it() {
    let dir = scratch("index-temp");
    let build = |name: &str, source: &str| {
        std::fs::write(dir.join(format!("{name}.rs")), source).expect("a source file");
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", name, "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg(name)
            .arg(format!("{name}.rs"))
            .output()
            .expect("bustc runs");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };

    let (code, text) = build(
        "elements",
        "fn counted(n: i64) -> i64 {\n    println!(\"counted {}\", n);\n    n\n}\n\nfn main() {\n    assert_eq!(vec![10, 20, 30][1], 20);\n    let array = [10, 20, 30][1];\n    let i = 4;\n    println!(\"{} {} {}\", array, vec![7, 8, 9][i - 3], vec![counted(4), counted(5)][1]);\n}\n",
    );
    assert_eq!(code, Some(0), "an index of a temporary builds: {text}");
    let ran = Command::new(dir.join("elements")).output().expect("the produced binary runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "counted 4\ncounted 5\n20 8 5\n",
        "the elements are built in source order and once"
    );

    // An element that owns a buffer is not this read's to copy: rustc's E0507 for a
    // vector, and the same sentence this build already gives a bound vector's index.
    let (code, text) = build(
        "owning",
        "fn main() {\n    println!(\"{}\", vec![String::from(\"a\"), String::from(\"b\")][0]);\n}\n",
    );
    assert_eq!(code, Some(1), "an owning element is refused: {text}");
    assert!(text.contains("E0507"), "with rustc's code: {text}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A borrow of an array literal is a place: the literal takes a slot whether or not the
/// position names a slice, so `(&[10, 20, 30])[1]` reads it inside the statement and a
/// `let` binding keeps it for the block. The slot is released where rustc releases a
/// temporary, so an element that owns heap memory is taken as well — the borrow keeps the
/// slot it reads from, and the elements are released at the end of the statement that
/// built them.
#[test]
fn a_borrow_of_an_array_temporary_is_a_place() {
    let dir = scratch("borrow-temp");
    let build = |name: &str, source: &str| {
        std::fs::write(dir.join(format!("{name}.rs")), source).expect("a source file");
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", name, "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg(name)
            .arg(format!("{name}.rs"))
            .output()
            .expect("bustc runs");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };

    let (code, text) = build(
        "places",
        "fn main() {\n    let bound = &[10, 20, 30];\n    let annotated: &[i64; 3] = &[10, 20, 30];\n    let slice: &[i64] = &[10, 20, 30];\n    println!(\"{} {} {} {}\", bound[1], annotated[1], slice[2], (&[10, 20, 30])[1]);\n}\n",
    );
    assert_eq!(code, Some(0), "a borrow of an array temporary is a place: {text}");
    let ran = Command::new(dir.join("places")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "20 20 30 20\n");

    // An element that owns heap memory takes the same slot: the binding extends it to
    // the block, a call argument's dies where the call does.
    let (code, text) = build(
        "owning",
        "fn take(xs: &[String]) -> usize { xs.len() }\nfn main() {\n    let r = &[String::from(\"a\")];\n    println!(\"{} {}\", r.len(), take(&[String::from(\"bc\")]));\n}\n",
    );
    assert_eq!(code, Some(0), "an owning array temporary is a place: {text}");
    let ran = Command::new(dir.join("owning")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1 1\n");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A view of a string the statement built: `String::from("abc").as_bytes()` takes a
/// temporary place for the string and the enclosing block releases it, so a view that
/// is bound to a `let` cannot name a freed buffer. rustc refuses that binding with
/// E0716; this build keeps the string alive to the end of the block instead, which is
/// a wider lifetime rather than a wrong value.
#[test]
fn a_view_of_a_string_temporary_reads_it_without_freeing_it_early() {
    let dir = scratch("string-view-temp");
    let build = |name: &str, source: &str| {
        std::fs::write(dir.join(format!("{name}.rs")), source).expect("a source file");
        let output = Command::new(bustc())
            .current_dir(&dir)
            .args(["--crate-name", name, "--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
            .arg(name)
            .arg(format!("{name}.rs"))
            .output()
            .expect("bustc runs");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };

    let (code, text) = build(
        "views",
        "fn first(byte: u8) -> u8 {\n    byte\n}\n\nfn main() {\n    let bound = String::from(\"abc\").as_bytes();\n    println!(\"{} {} {} {}\", String::from(\"abc\").as_bytes()[1], String::from(\"abc\").as_str().len(), first(String::from(\"abc\").as_bytes()[1]), bound[2]);\n}\n",
    );
    assert_eq!(code, Some(0), "a view of a string temporary builds: {text}");
    let ran = Command::new(dir.join("views")).output().expect("the produced binary runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "98 3 98 99\n");

    let _ = std::fs::remove_dir_all(&dir);
}
