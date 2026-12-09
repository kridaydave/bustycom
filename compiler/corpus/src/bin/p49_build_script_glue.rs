//! The shapes a build script's own code is written in: `env::var` answering
//! `Result<String, VarError>`, `String::split` walked by a `for` loop, a `const`
//! declared inside a block, a function whose last statement ends the process, and
//! `Option::unwrap_or_else` with a closure that never runs.
//!
//! Every line is compared with `rustc`'s own output by `corpus_diff`, and the
//! environment it reads is the one it was started with: a name nothing sets, and
//! a value split the way a version string is split. The last line ends the process
//! with status 4 on purpose — it is the shape a build script's own error path has,
//! and rustc's binary exits 4 there too, which is what the comparison reads.

use std::env::VarError;
use std::process::Command;

/// A version string's minor number, the way `proc-macro2`'s build script reads
/// one: split on dots, skip the major, parse what is left.
fn minor_of(version: &str) -> Option<u32> {
    let mut pieces = version.split('.');
    if pieces.next() != Some("rustc 1") {
        return None;
    }
    pieces.next()?.parse().ok()
}

/// A function whose last statement does not return: rustc types the block `!`,
/// which is what lets a `String` body end this way.
fn fail(code: i32) -> String {
    std::process::exit(code);
}

fn keep(n: i64) -> String {
    if n > 0 {
        return String::from("kept");
    }
    fail(3)
}

fn main() {
    println!("minor {}", minor_of("rustc 1.100.1 (20ddd0171 2026-11-25)").unwrap_or(0));
    println!("minor none {}", minor_of("gcc 9").is_none());

    // `for` over `split`: one segment per turn, in order.
    let mut parts = 0;
    for part in "a.bb.ccc".split('.') {
        println!("part {} {}", parts, part.len());
        parts = parts + 1;
    }
    println!("parts {}", parts);

    // A `const` in a block: a name with one typed value, read after it.
    const ENOTEMPTY: i32 = 39;
    println!("const {}", ENOTEMPTY);

    // `env::var`: a name this program sets for a child, one nothing sets, and the
    // two renderings of the reason a lookup failed.
    match std::env::var("CAPY_P49_UNSET") {
        Ok(value) => println!("unset ok {}", value.len()),
        Err(err) => {
            println!("unset {}", err);
            println!("unset debug {:?}", err);
            println!("unset present {}", err == VarError::NotPresent);
        }
    }

    let probe = Command::new("sh")
        .arg("-c")
        .arg("printf %s 2.7.1")
        .output()
        .unwrap();
    let text = std::str::from_utf8(&probe.stdout).unwrap();
    println!("probe {} {}", text.len(), minor_of(text).unwrap_or(0));

    // `unwrap_or_else`: the closure is built and never called where the payload is
    // there, and it answers the payload's type where it is not.
    println!("keep {}", keep(1));
    let present: Option<i64> = Some(7);
    println!("else some {}", present.unwrap_or_else(|| fail_number()));
    let missing: Option<i64> = None;
    println!("else none {}", missing.unwrap_or_else(|| fail_number()));

}

fn fail_number() -> i64 {
    std::process::exit(4);
}
