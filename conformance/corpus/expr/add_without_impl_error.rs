// kind = "error"
// code = "E0369"
//
// The control for the impl cases beside it: declaring a row for `Add` gives
// `a + b` no lowering, and a struct with no `Add` impl must keep refusing the
// operator by name — rustc's E0369 — rather than falling back on the arithmetic
// the operands happen to hold. A row that made this compile, or made it print
// something, would be a miscompile wearing the operator's clothes.
// ---
struct S(u8);

fn main() {
    let a = S(1);
    let b = S(2);
    let c = a + b;
    println!("{}", c.0);
}
