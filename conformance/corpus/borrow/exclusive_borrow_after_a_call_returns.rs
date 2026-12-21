// kind = "pass"
// stdout = "12\n"
// exit = 0
//
// The same two calls with their order swapped: `peek(&mut m)` is made and returns
// before `&mut m` is taken for the outer call, so the first loan is dead at the
// second. This is the pair `exclusive_borrow_live_across_a_later_call.rs` refuses,
// read the other way round, and it separates a liveness rule from a rule that only
// counts how many loans one statement wrote.
// ---
fn take(a: u8, b: &mut u8) -> u8 {
    a + *b
}
fn peek(x: &mut u8) -> u8 {
    *x
}
fn main() {
    let mut m = 6u8;
    println!("{}", take(peek(&mut m), &mut m));
}
