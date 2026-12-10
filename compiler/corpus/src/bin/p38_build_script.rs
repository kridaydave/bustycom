// The shape most published crates' build scripts are written in: spawn the
// compiler with `--version`, read its stdout, split the answer on dots, parse a
// number out of it — plus the child's exit code and both of its streams, which
// is what makes the spawn part of the run observable.
use std::ffi::OsString;
use std::process::{Command, ExitStatus};
use std::str;

fn code_of(status: ExitStatus) -> i32 {
    match status.code() {
        Some(code) => code,
        None => -1,
    }
}

fn minor_of(version: &str) -> Option<u32> {
    let mut pieces = version.split('.');
    if pieces.next() != Some("rustc 1") {
        return None;
    }
    pieces.next()?.parse().ok()
}

fn main() {
    // The whole probe over a pipe: the child's bytes, decoded, then split.
    let versioned = Command::new("sh")
        .arg("-c")
        .arg("printf rustc 2.7.1")
        .output()
        .unwrap();
    println!("versioned={}", code_of(versioned.status));
    let text = str::from_utf8(&versioned.stdout).unwrap();
    let mut lines = text.split(' ');
    let head = lines.next().unwrap();
    println!("head={}", head);

    let probe = "rustc 1.96.1 (2fc2bb6ac 2025-09-11)";
    match minor_of(probe) {
        Some(value) => println!("minor={}", value),
        None => println!("minor=none"),
    }
    match minor_of("rustc 1") {
        Some(value) => println!("short={}", value),
        None => println!("short=none"),
    }

    // `args` takes the owned form this build declares — a vector of `OsString`,
    // which rustc's `S: AsRef<OsStr>` bound accepts as well.
    let mut words: Vec<OsString> = Vec::new();
    words.push(OsString::from("-c"));
    words.push(OsString::from("printf out; printf err >&2; exit 4"));
    let out = Command::new("sh").args(words).output().unwrap();
    println!("code={}", code_of(out.status));
    println!("ok={}", out.status.success());
    println!("stdout={}", str::from_utf8(&out.stdout).unwrap());
    println!("stderr={}", str::from_utf8(&out.stderr).unwrap());

    // A `Command` built a statement at a time is the other way the same child is
    // written, and it has to be the same child.
    let mut stepwise = Command::new("sh");
    stepwise.arg("-c").arg("exit 0");
    let done = stepwise.output().unwrap();
    println!("second={}", code_of(done.status));
}
