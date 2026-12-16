// kind = "pass"
// stdout = "41\n42\n84\n"
// exit = 0
//
// A `Deref` whose `Target` is a trait object — the shape `anyhow::Error` has,
// `impl Deref for Error { type Target = dyn StdError + Send + Sync }`. The methods
// a call reaches on the wrapper are the object's: `poke` is the trait's own
// declaration at its vtable slot, `bump` needs the `DerefMut` level beside it, and
// `twice` is a method the declaration *provides*, so the body that runs is the
// declaration's with `Self` bound to the implementing type. The values printed back
// prove the call landed on the wrapper's own field, not on a copy of it.
// ---
use std::ops::{Deref, DerefMut};

trait Poke {
    fn poke(&self) -> i32;

    fn bump(&mut self);

    fn twice(&self) -> i32 {
        self.poke() * 2
    }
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

fn main() {
    let mut wrapper = Wrapper { inner: Counter { n: 41 } };
    println!("{}", wrapper.poke());
    wrapper.bump();
    println!("{}", wrapper.poke());
    println!("{}", wrapper.twice());
}
