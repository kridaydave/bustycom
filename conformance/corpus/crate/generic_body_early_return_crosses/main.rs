// kind = "pass"
// stdout = "1 2\n"
// exit = 0
//
// A **bare `return` inside an arm** in a generic function, called across a crate
// boundary. This is the commonest way a real generic function exits early, and it
// was withheld with `an operand that is not a value read out of a local`: the arm
// that does *not* return is the `else` of an `if` with no `else`, and the value it
// falls through with is `()`.
//
// The unit assignment crosses as its own record rather than being dropped, because
// a body that lost a statement would compile a shorter function than the library
// wrote.
// ---
fn main() {
    println!("{} {}", helper::early(true, 1u8, 2u8), helper::early(false, 1u8, 2u8));
}
