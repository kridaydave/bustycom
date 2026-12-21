// The loan of `m` written for the outer call is held at that call, and the second
// `&mut m` is taken while the outer call is still collecting arguments — so the
// first is live at the second, which is E0499 at the inner `&mut m`. The mirror
// image, `take(peek(&mut m), &mut m)`, is a program rustc runs, because the inner
// call has returned before the outer borrow is written: the pair is what separates
// "the first loan's last use precedes the second loan on this path" from a rule
// that only asks whether two loans were written under the same call.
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
