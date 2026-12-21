// kind = "error"
// code = "E0499"
//
// The direction the repair must not take: `take(&mut m, peek(&mut m))` holds the
// first loan at the outer call, and the second is written while that call is still
// collecting its arguments — rustc's E0499 at the inner `&mut m`. Two loans under
// two calls are sequential only when the outer call's argument is finished first,
// which is the neighbouring program (`exclusive_borrow_after_a_call_returns.rs`);
// asking which call a loan belongs to and not whether that call encloses the second
// loan accepts this one.
// ---
fn take(a: &mut u8, b: u8) -> u8 {
    *a + b
}
fn peek(x: &mut u8) -> u8 {
    *x
}
fn main() {
    let mut m = 6u8;
    println!("{}", take(&mut m, peek(&mut m)));
}
