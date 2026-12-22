// A closure's `Clone` is its captures' own, and a capture is asked as its
// environment holds it. A closure that writes a local captures it by `&mut`, and
// rustc's builtin impl is `impl<T: ?Sized> Clone for &T` — the shared borrow
// alone — so the closure takes no `Clone`. The sentence names the borrow rather
// than the closure (`&mut i64: Clone`), which is what proves the per-capture
// question ran: an answer read off the captured value's own type asked
// `i64: Clone`, held, and accepted the program rustc refuses.
fn need<T: Clone>(_: T) {}

fn main() {
    let mut x = 1i64;
    let c = || {
        x += 1;
    };
    need(c);
    println!("{}", x);
}
