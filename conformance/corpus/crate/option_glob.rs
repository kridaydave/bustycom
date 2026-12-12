// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A glob over `core::option` brings the re-export it holds — the module declares
// nothing itself — the same way `crate/core_result_glob.rs` does for `Result`.
// ---
use core::option::*;

fn main() {
    let value: Option<i32> = Some(5);
    match value {
        Some(number) => println!("{}", number),
        None => println!("none"),
    }
}
