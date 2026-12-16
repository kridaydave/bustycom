// The obligation an `impl` carries and a parameter's bound does not: `trait Num:
// Copy` makes `impl Num for S` a promise that `S: Copy`, and rustc refuses the
// impl for a type that is not `Copy` with E0277 ("the trait bound `S: Copy` is not
// satisfied").
//
// Nothing in this file names `Copy` outside the declaration, so no `Copy` row
// exists when the supertrait list is read. A build that keeps a marker by name and
// never asks it accepts this — the same crate refused or accepted depending on
// whether some other item happened to name `Copy` first.
trait Num: Copy {}

struct S {
    text: String,
}

impl Num for S {}

fn main() {
    let s = S { text: String::from("x") };
    println!("{}", s.text);
}
