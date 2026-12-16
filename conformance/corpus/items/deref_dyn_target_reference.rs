// kind = "pass"
// stdout = "2\n2\n"
// exit = 0
//
// The object target reached from a *reference* to the wrapper: `take(&mut w)` runs
// `w.bump()` where `t: &mut Wrapper` and `Wrapper: DerefMut<Target = dyn Poke>`. The
// level's receiver is reborrowed (`&*w`), so the write lands in the wrapper's own
// field and the read after the call sees it; the value printed back proves it is not
// a copy.
// ---
use std::ops::{Deref, DerefMut};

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

impl DerefMut for Wrapper {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

fn take(wrapper: &mut Wrapper) -> i32 {
    wrapper.bump();
    wrapper.poke()
}

fn main() {
    let mut wrapper = Wrapper { inner: Counter { n: 1 } };
    println!("{}", take(&mut wrapper));
    println!("{}", wrapper.poke());
}
