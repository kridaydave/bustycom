// kind = "pass"
// stdout = "unset environment variable not found\nunset debug NotPresent\nunset present true\nconst 39\npart 0 1\npart 1 2\npart 2 3\nminor 100\nminor none true\nelse some 7\n"
// exit = 4
// notes = "`env::var` with `VarError`, a block `const`, `for` over `split`, and a body that ends the process."
// ---
//
// `env::var` answering rustc's `Result<String, VarError>`: a name nothing sets,
// the reason rendered both ways, and the `==` a build script asks. Beside it, two
// shapes its own code is written in — a `const` inside a block, and a `for` loop
// over `split` — and a body that ends the process, which is why this case's exit
// status is 4 rather than 0.
use std::env::VarError;

fn minor_of(version: &str) -> Option<u32> {
    let mut pieces = version.split('.');
    if pieces.next() != Some("rustc 1") {
        return None;
    }
    pieces.next()?.parse().ok()
}

fn fail(code: i32) -> String {
    std::process::exit(code);
}

fn main() {
    match std::env::var("CAPY_CONFORMANCE_UNSET") {
        Ok(value) => println!("unset ok {}", value.len()),
        Err(err) => {
            println!("unset {}", err);
            println!("unset debug {:?}", err);
            println!("unset present {}", err == VarError::NotPresent);
        }
    }
    const ENOTEMPTY: i32 = 39;
    println!("const {}", ENOTEMPTY);
    let mut parts = 0;
    for part in "a.bb.ccc".split('.') {
        println!("part {} {}", parts, part.len());
        parts = parts + 1;
    }
    println!("minor {}", minor_of("rustc 1.100.1 (20ddd0171 2026-11-25)").unwrap_or(0));
    println!("minor none {}", minor_of("gcc 9").is_none());
    let some: Option<i64> = Some(7);
    println!("else some {}", some.unwrap_or_else(|| 0));
    let _ = fail(4);
}
