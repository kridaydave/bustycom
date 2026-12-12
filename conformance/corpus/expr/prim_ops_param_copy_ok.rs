// kind = "pass"
// stdout = "17\n"
// exit = 0
//
// The same body with the declaration's `Copy` marker, which is what licenses
// reading `b` twice — the counterpart of the refusal beside it, so a rule that
// refused every reuse would fail here rather than pass quietly.
// ---
use core::ops::Add;

fn chain<T: Copy + Add<Output = T>>(a: T, b: T) -> T {
    (a + b) + b
}

fn main() {
    println!("{}", chain(9u8, 4u8));
}
