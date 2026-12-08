// kind = "pass"
// stdout = "true=0\nfalse=1\nthree=3\ntrue-ok=true\nfalse-ok=false\n"
// exit = 0
//
// A child's exit code, read the way a build script reads it: spawn, wait, and ask
// the status what the number was. `true` and `false` are the cheapest honest pair
// — one prints nothing and exits 0, the other exits 1 — and the third case shows
// the code is a number rather than an equality.
// ---
use std::process::{Command, ExitStatus};

fn code_of(status: ExitStatus) -> i32 {
    match status.code() {
        Some(code) => code,
        None => -1,
    }
}

fn run(script: &str) -> ExitStatus {
    let output = Command::new("sh").arg("-c").arg(script).output().unwrap();
    output.status
}

fn main() {
    println!("true={}", code_of(run("true")));
    println!("false={}", code_of(run("false")));
    println!("three={}", code_of(run("exit 3")));
    println!("true-ok={}", run("true").success());
    println!("false-ok={}", run("false").success());
}
