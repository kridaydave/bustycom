// kind = "pass"
// stdout = "7 9\n"
// exit = 0
//
// The trait arguments of two impls are read at the instantiation their self types
// force, and those are one substitution. `impl<T> Borrow<T> for Wrap<T>` gives the
// subject's parameter `T`; beside `impl Borrow<i64> for Wrap<u8>` the subject fixes
// that parameter to `u8`, so the arguments there are `u8` and `i64` — two types,
// and no impl of one type twice. Compared on its own the parameter met `i64` (a
// parameter meets whatever its bounds admit), the pair read as a conflict, and a
// program rustc compiles was refused `E0119`.
//
// The program runs, so the acceptance is a behaviour and not only an absent
// sentence: the blanket impl answers `borrow` for `Wrap(7u8)` and prints 7.
// ---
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
