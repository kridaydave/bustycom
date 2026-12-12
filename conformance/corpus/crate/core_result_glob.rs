// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A glob over a shipped module brings the re-export it holds: `core::result`
// declares nothing itself, it re-exports `std::result::Result`, and `*` has to
// carry that binding into this module the way it carries a declared item.
// ---
use core::result::*;

fn main() {
    let value: Result<i32, i32> = Ok(5);
    match value {
        Ok(number) => println!("{}", number),
        Err(_) => println!("none"),
    }
}
