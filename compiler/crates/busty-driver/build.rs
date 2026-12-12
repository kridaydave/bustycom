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

/// The runtimes, by stem: `src/<stem>.c` in, `<stem>.o` in `OUT_DIR` out.
const RUNTIMES: [&str; 2] = ["hashmap_runtime", "std_runtime"];

/// The flags the runtimes are built with: `-fPIC` because they are linked into PIE
/// executables, `-O2` because they are the hot leaves of the program's own work.
/// They are the flags the link-time build used, so the objects are the same ones.
const FLAGS: [&str; 2] = ["-O2", "-fPIC"];

fn main() {
    for stem in RUNTIMES {
        println!("cargo:rerun-if-changed=src/{stem}.c");
    }
    println!("cargo:rerun-if-env-changed=CC");
    let (program, words) = cc_words();
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let src_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it")).join("src");
    for stem in RUNTIMES {
        compile(&program, &words, &src_dir, &out_dir, stem);
    }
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
