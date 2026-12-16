// kind = "error"
// code = "E0596"
//
// A `&mut self` method of an object target, with no `DerefMut` beside the `Deref`.
// The method exists — the trait declares it — so the answer is the *borrow*, not a
// missing method: rustc refuses `w.bump()` with `E0596`, "cannot borrow data in
// dereference of `Wrapper` as mutable". The same code here, so a build that took the
// shared level and dispatched the write fails this case rather than passing it.
// ---
use std::ops::Deref;

trait Poke {
    fn poke(&self) -> i32;

    fn bump(&mut self);
}

struct Counter {
    n: i32,
}

impl Poke for Counter {
    fn poke(&self) -> i32 {
        self.n
    }

    fn bump(&mut self) {
        self.n = self.n + 1;
    }
}

struct Wrapper {
    inner: Counter,
}

impl Deref for Wrapper {
    type Target = dyn Poke;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

fn main() {
    let mut wrapper = Wrapper { inner: Counter { n: 41 } };
    wrapper.bump();
    println!("{}", wrapper.poke());
}
