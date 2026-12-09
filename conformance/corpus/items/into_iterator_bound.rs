// kind = "pass"
// stdout = "0\n0\n2\n"
// exit = 0
//
// `IntoIterator` as a bound. The trait is declared in the floor; its impls are the
// shapes the `for` lowering already walks — a `Vec<T>` and a `[T; N]`, whose item is
// the element — rather than `impl` blocks this build cannot write, and the item the
// bound asks for is checked against what the subject yields.
// ---
use core::iter::IntoIterator;

fn count<I>(iter: I) -> i64
where
    I: IntoIterator<Item = i64>,
{
    0
}

struct Holder<I: IntoIterator<Item = i64>> {
    inner: I,
}

fn main() {
    let v: Vec<i64> = Vec::new();
    println!("{}", count(v));
    let a = [1i64, 2, 3];
    println!("{}", count(a));
    let h = Holder { inner: [4i64, 5] };
    println!("{}", h.inner.len());
}
