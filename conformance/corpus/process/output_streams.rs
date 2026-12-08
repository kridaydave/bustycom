// kind = "pass"
// stdout = "code=3\nok=false\nout=hello\nbytes=5\nerr=oops\ntagged=from-child\nquiet=0\n"
// exit = 0
//
// The child's two streams, read to their end while it runs: `output()` collects
// stdout and stderr on pipes so neither can block the other, and the exit status
// arrives beside them. The environment case shows the child inherits the parent's
// and takes one variable of its own.
// ---
use std::process::{Command, ExitStatus};
use std::str;

fn code_of(status: ExitStatus) -> i32 {
    match status.code() {
        Some(code) => code,
        None => -1,
    }
}

fn main() {
    let out = Command::new("sh")
        .arg("-c")
        .arg("printf hello; printf oops >&2; exit 3")
        .output()
        .unwrap();
    println!("code={}", code_of(out.status));
    println!("ok={}", out.status.success());
    println!("out={}", str::from_utf8(&out.stdout).unwrap());
    println!("bytes={}", out.stdout.len());
    println!("err={}", str::from_utf8(&out.stderr).unwrap());

    let tagged = Command::new("sh")
        .arg("-c")
        .arg("printf $BUSTY_CASE")
        .env("BUSTY_CASE", "from-child")
        .output()
        .unwrap();
    println!("tagged={}", str::from_utf8(&tagged.stdout).unwrap());

    // A child that writes nothing to either stream: both are empty, not absent.
    let quiet = Command::new("true").output().unwrap();
    println!("quiet={}", quiet.stdout.len() + quiet.stderr.len());
}
