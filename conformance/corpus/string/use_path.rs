// kind = "refuse"
// stdout = "x\n"
// exit = 0
// code = "BUSTY002"
//
// `use std::string::String;`: rustc re-exports the type from `alloc::string`, and
// here the name is the prelude's rather than an item in a module a `use` can
// reach, so the import is refused by name instead of telling the crate that `std`
// has no `String`.
// ---
use std::string::String;

fn main() {
    let s = String::from("x");
    println!("{}", s);
}
