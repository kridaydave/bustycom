// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// `use std::string::String;`: rustc re-exports the type from `alloc::string`, and
// this build binds the name the prelude already provides, so the import resolves
// and the program is the one rustc builds. (This case was a `BUSTY002` refusal
// until the `alloc`/`String` import surface landed.)
// ---
use std::string::String;

fn main() {
    let s = String::from("x");
    println!("{}", s);
}
