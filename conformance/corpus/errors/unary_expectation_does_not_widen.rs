// kind = "error"
// code = "E0308"
//
// The boundary the unary expectation must not cross: `!` on an integer is an
// integer, so binding it to a `bool` is a mismatch however far the expectation
// travels into the operand. A build that let `!(1 << 1)` become a `bool` because
// the position asked for one would have compiled a program rustc refuses.
// ---
fn main() {
    let x: bool = !(1 << 1);
    println!("{}", x);
}
