// kind = "error"
// code = "E0423"
//
// A type alias written where a value belongs: rustc's "cannot find value `P` in
// this scope", with a note that a type alias named `P` exists in another
// namespace. The name exists, so the answer is not one of the "cannot find
// type" codes the same spelling gets in a type position; and it is a diagnostic
// with a code, not a body the checker drops — a body that fails without saying
// why is the internal invariant `BUSTY001`, which no program that parses may
// reach.
// ---
mod m {
    pub type P = u8;
}

use m::P;

fn main() {
    let x = P;
    println!("{}", x);
}
