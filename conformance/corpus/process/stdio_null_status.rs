// kind = "pass"
// stdout = "code=4\nok=false\nlen=3\nenv=1\ngone=5\n"
// exit = 0
//
// `Stdio` on a `Command`: `stderr(Stdio::null())` with `status()`, a `piped()`
// stdout read through `output()`, and the two environment calls that decide what
// the child inherits — `env` gives it a variable and `env_remove` takes one away.
// ---
use std::process::{Command, Stdio};

fn main() {
    let quiet = Command::new("sh").arg("-c").arg("exit 4").stderr(Stdio::null()).status().unwrap();
    println!("code={}", quiet.code().unwrap());
    println!("ok={}", quiet.success());
    let noisy = Command::new("sh").arg("-c").arg("printf abc").stdout(Stdio::piped()).stderr(Stdio::null()).output().unwrap();
    println!("len={}", noisy.stdout.len());
    let given = Command::new("sh").arg("-c").arg("printf %s \"$BUSTY_X\"").env("BUSTY_X", "y").output().unwrap();
    println!("env={}", given.stdout.len());
    let taken = Command::new("sh").arg("-c").arg("printf %s \"${BUSTY_X-unset}\"").env("BUSTY_X", "y").env_remove("BUSTY_X").output().unwrap();
    println!("gone={}", taken.stdout.len());
}
