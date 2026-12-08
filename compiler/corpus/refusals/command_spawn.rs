// `Command::spawn`: a child this build starts and does not wait for. rustc has
// the method, so it is refused by name rather than reported missing.
use std::process::Command;

fn main() {
    let mut command = Command::new("sh");
    let child = command.spawn();
    println!("{}", 1);
}
