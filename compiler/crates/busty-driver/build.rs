//! Compile the two C runtimes into the objects this compiler embeds.
//!
//! `hashmap_runtime.c` and `std_runtime.c` are linked into every binary `bustc`
//! produces — the map table, float formatting, `str::replace`, the `catch_unwind`
//! checkpoint — and they are C, so something has to turn them into objects. Until
//! now that something ran at the *first* binary link on each host: two `cc -c`
//! runs, the larger of which put a `cc1` of 37 MB inside that link's process tree.
//! A `hello` build on a fresh host peaked at 44.0 MB of tree RSS, two thirds of it
//! the C front end and none of it the compiler's own 6.0 MB.
//!
//! Nothing about those objects varies with the program being linked: the sources
//! are literals in this crate and the flags are fixed. So they are built here,
//! once, when the compiler itself is built, and embedded with `include_bytes!`.
//! The first link now costs what every later link costs, and no link needs a C
//! compiler of its own.
//!
//! A build with no C compiler fails here, with that message, rather than at the
//! first link: a compiler that links binaries needs a C compiler, and a `cargo
//! build` is a better place to learn it than a user's first `bustc`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The digest the compiler reports for each runtime, from the same file the
/// crate's `sha256` module compiles: one implementation, so the number `build.rs`
/// records and the number a reader can recompute cannot drift apart.
mod sha256 {
    include!("src/sha256.rs");
}

/// The runtimes, by stem: `src/<stem>.c` in, `<stem>.o` in `OUT_DIR` out.
const RUNTIMES: [&str; 2] = ["hashmap_runtime", "std_runtime"];

/// The flags the runtimes are built with: `-fPIC` because they are linked into PIE
/// executables, `-O2` because they are the hot leaves of the program's own work.
/// They are the flags the link-time build used, so the objects are the same ones.
const FLAGS: [&str; 4] = ["-Os", "-fPIC", "-fno-asynchronous-unwind-tables", "-fno-unwind-tables"];

fn main() {
    for stem in RUNTIMES {
        println!("cargo:rerun-if-changed=src/{stem}.c");
    }
    println!("cargo:rerun-if-env-changed=CC");
    let (program, words) = cc_words();
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let src_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it")).join("src");
    // What each runtime's object was built from, written beside it and embedded in
    // the compiler. Cargo decides whether this script runs again by *mtime*, so a
    // `std_runtime.c` that is edited, built and then restored from an older copy
    // leaves the mutated object here while the tree reads pristine — a compiler
    // that prints the wrong value from a clean checkout, with `cargo build` saying
    // nothing (BUST-271: a list push that copied 8 bytes of a 16-byte element).
    // The digest makes that state visible instead of silent: `-vV` reports it and
    // `tests/runtime_provenance.rs` holds it against the tree. It is also what
    // decides whether the object present is kept, so any run of this script
    // repairs a runtime whose source no longer matches it.
    let mut provenance = String::from("// Written by build.rs: the C each embedded runtime object was built from.\n");
    for stem in RUNTIMES {
        let source = std::fs::read(src_dir.join(format!("{stem}.c")))
            .unwrap_or_else(|e| panic!("could not read src/{stem}.c: {e}"));
        let digest = sha256::hex(&source);
        if !kept_object(&out_dir, stem, &digest) {
            compile(&program, &words, &src_dir, &out_dir, stem);
            record(&out_dir, stem, &digest);
        }
        provenance.push_str(&format!(
            "/// `{stem}.c`, as it was when the `{stem}.o` beside this file was built.\n\
             pub const {}_SOURCE_SHA256: &str = \"{digest}\";\n",
            stem.to_uppercase()
        ));
    }
    std::fs::write(out_dir.join("runtime_provenance.rs"), provenance)
        .unwrap_or_else(|e| panic!("could not write the runtime provenance: {e}"));
    embedded_texts(&src_dir, &out_dir);
}

/// The embedded Rust source the compiler splices into a crate: one file per
/// literal under `src/embedded/`, with its comment lines dropped into
/// `OUT_DIR/<NAME>.txt` and emitted into `embedded_text.rs` as a `&'static str`.
///
/// The comment lines are the quarter of that text no compile ever splices, and
/// the image is the `portable:2k` peak: leaving them in `.rodata` costs that row
/// a kilobyte per kilobyte of prose. The source file keeps them — they document
/// the surface — and the copy the image carries does not.
fn embedded_texts(src_dir: &Path, out_dir: &Path) {
    let dir = src_dir.join("embedded");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("could not list {}: {e}", dir.display()))
        .map(|entry| entry.expect("a readable embedded-text entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .map(|path| {
            let name = path.file_stem().and_then(|stem| stem.to_str())
                .and_then(|stem| stem.strip_suffix(".rs"))
                .unwrap_or_else(|| panic!("{} has no literal name", path.display()));
            (name.to_owned(), path)
        })
        .collect();
    files.sort();
    let mut module = String::from("// Written by build.rs from src/embedded/*.rs.txt.\n");
    for (name, path) in files {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
        let stripped = strip_comment_lines(&text);
        std::fs::write(out_dir.join(format!("{name}.txt")), &stripped)
            .unwrap_or_else(|e| panic!("could not write {name}.txt: {e}"));
        module.push_str(&format!(
            "pub static {name}: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/{name}.txt\"));\n"
        ));
    }
    std::fs::write(out_dir.join("embedded_text.rs"), module)
        .unwrap_or_else(|e| panic!("could not write embedded_text.rs: {e}"));
}

/// The same rule [`crate::prelude::push_without_comment_lines`] applies at
/// splice time, applied here so the comment lines never reach the image.
fn strip_comment_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut raw_hashes: Option<usize> = None;
    let mut in_string = false;
    for line in text.split_inclusive('\n') {
        let b = line.as_bytes();
        let mut comment = false;
        let mut first_code = true;
        let mut i = 0;
        while i < b.len() {
            if let Some(hashes) = raw_hashes {
                if b[i] == b'"' && (1..=hashes).all(|k| b.get(i + k) == Some(&b'#')) {
                    raw_hashes = None;
                    i += 1 + hashes;
                    continue;
                }
                i += 1;
                continue;
            }
            if in_string {
                match b[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        in_string = false;
                        i += 1;
                    }
                    _ => i += 1,
                }
                continue;
            }
            if first_code && !b[i].is_ascii_whitespace() {
                first_code = false;
                if b[i] == b'/' && b.get(i + 1) == Some(&b'/') {
                    comment = true;
                    break;
                }
            }
            if b[i] == b'r' {
                let mut hashes = 0;
                let mut k = i + 1;
                while b.get(k) == Some(&b'#') {
                    hashes += 1;
                    k += 1;
                }
                if b.get(k) == Some(&b'"') {
                    raw_hashes = Some(hashes);
                    i = k + 1;
                    continue;
                }
            }
            if b[i] == b'"' {
                in_string = true;
            }
            i += 1;
        }
        if !comment {
            out.push_str(line);
        }
    }
    out
}

/// Whether the object an earlier run left in `OUT_DIR` is the one *this* source
/// compiles to: its recorded source digest is this source's, and the object beside
/// the record still has the bytes that run wrote.
fn kept_object(out_dir: &Path, stem: &str, source_digest: &str) -> bool {
    let Ok(recorded) = std::fs::read_to_string(out_dir.join(format!("{stem}.provenance"))) else {
        return false;
    };
    let (Some(source), Some(object)) = (field(&recorded, "source"), field(&recorded, "object")) else {
        return false;
    };
    let Ok(bytes) = std::fs::read(out_dir.join(format!("{stem}.o"))) else {
        return false;
    };
    source == source_digest && object == sha256::hex(&bytes)
}

/// The digests of the source an object was compiled from and of the object itself,
/// written only after `cc` exited 0 — a truncated object from a killed build
/// therefore never carries a record that would keep it.
fn record(out_dir: &Path, stem: &str, source_digest: &str) {
    let object = std::fs::read(out_dir.join(format!("{stem}.o")))
        .unwrap_or_else(|e| panic!("could not read the {stem}.o it just built: {e}"));
    let record = format!("source {source_digest}\nobject {}\n", sha256::hex(&object));
    std::fs::write(out_dir.join(format!("{stem}.provenance")), record)
        .unwrap_or_else(|e| panic!("could not record the provenance of {stem}.o: {e}"));
}

/// One `name <hex>` line of a record.
fn field<'a>(record: &'a str, name: &str) -> Option<&'a str> {
    record.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
}

/// `CC` as the program to run and the words before its flags, split on whitespace
/// rather than by a shell. `cc` when it is unset, the compiler every host this
/// repository measures on has.
fn cc_words() -> (String, Vec<String>) {
    let named = std::env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    let mut words: Vec<String> = named.split_whitespace().map(str::to_owned).collect();
    let program = match words.is_empty() {
        true => "cc".to_owned(),
        false => words.remove(0),
    };
    (program, words)
}

/// Compile one runtime, or stop the build with the compiler's own words.
fn compile(program: &str, words: &[String], src_dir: &Path, out_dir: &Path, stem: &str) {
    let source = src_dir.join(format!("{stem}.c"));
    let object = out_dir.join(format!("{stem}.o"));
    let output = Command::new(program)
        .args(words)
        .arg("-c")
        .args(FLAGS)
        .arg("-o")
        .arg(&object)
        .arg(&source)
        .output();
    let output = match output {
        Ok(output) => output,
        Err(e) => panic!(
            "could not run `{program}` to build the {stem} runtime: {e}. This compiler links \
             binaries with a C compiler and carries these objects inside itself; set CC to one."
        ),
    };
    if !output.status.success() {
        // What failed and what it was for: a compiler that answers with no stderr at
        // all (`CC=/bin/false`) otherwise leaves a build with nothing to act on.
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let said = match stderr.is_empty() {
            true => format!("`{program}` exited with {} and said nothing", output.status),
            false => stderr,
        };
        panic!(
            "`{stem}.c` did not compile with `{program}`: it is the C half of this \
             compiler (`{}`), linked into every binary `bustc` produces, and it is built \
             here because a link must not need a C compiler of its own.\n{said}",
            source.display()
        );
    }
}
