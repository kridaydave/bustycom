// Two impls of one trait whose trait arguments are one type only where the self
// types leave them open: `impl<T> Borrow<T> for Wrap<T>` beside `impl Borrow<i64>
// for Wrap<u8>`. The subject says `T = u8`, so the arguments are `u8` and `i64` and
// there is no impl of one type twice — a pair rustc accepts and this build refused
// `E0119` while it compared the arguments on their own.
use std::borrow::Borrow;

struct Wrap<T>(T);

impl<T> Borrow<T> for Wrap<T> {
    fn borrow(&self) -> &T {
        &self.0
    }
}

static BASE: i64 = 9;

impl Borrow<i64> for Wrap<u8> {
    fn borrow(&self) -> &i64 {
        &BASE
    }
}

fn main() {
    let w = Wrap(7u8);
    let v: &u8 = w.borrow();
    println!("{} {}", v, BASE);
}
