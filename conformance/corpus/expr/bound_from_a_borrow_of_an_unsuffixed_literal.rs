// kind = "pass"
// stdout = "true true\ntrue\ntrue\n"
// exit = 0
//
// An unsuffixed literal behind a borrow takes its width from the other side of the
// comparison, which is the unification rustc does: `&&n < &&7` over a `u8` is
// `&&u8` against `&&7`, so the `7` is a `u8`. Only a *settled* type on the left can
// name it, and only a borrow chain of the same depth — one borrow of a literal is
// one borrow of a number.
//
// Both sides of this rule were missing. With nothing to name it the literal fell
// back to `i32` and the pair was `can't compare `&&u8` with `&&i32``, on a program
// rustc runs; the single-reference spelling, `&n < &7`, refused the same way, so
// this was never specific to the double borrow. What the left side hands the right
// is its own type, and the borrow's pointee hint carries the width the rest of the
// way down.
//
// A literal on the *left* of a borrowed comparison is still refused (`&7 < &n`):
// the operands are checked left to right, so the width would have to be read from a
// right operand that has not been checked yet.
// ---
fn main() {
    let n = 5u8;
    println!("{} {}", &&n < &&7, &n < &7);
    let wide = 300u32;
    println!("{}", &wide > &299);
    let f = 1.5f64;
    println!("{}", &&f > &&1.25);
}
