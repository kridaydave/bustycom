// kind = "error"
// code = "E0277"
// ---
// An `impl` owes its trait's marker supertrait: `trait Num: Copy` makes `impl Num
// for S` a promise that `S: Copy`, and a struct holding a `String` is not. rustc
// refuses the block with E0277, and so does this build — the refusal a build that
// keeps a marker by name and never asks it would miss.
trait Num: Copy {}

struct S {
    text: String,
}

impl Num for S {}

fn main() {
    let s = S { text: String::from("x") };
    println!("{}", s.text);
}
