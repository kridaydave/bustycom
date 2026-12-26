// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `Self::Target` inside an `impl DerefMut`: rustc has `DerefMut: Deref` and the
// binding is `Deref`'s, which the prelude's two traits record in their impl rows
// rather than a declaration list. syn's `NoDrop::deref_mut` writes
// `fn deref_mut(&mut self) -> &mut Self::Target`; reading it from the type's own
// `impl Deref` row is what answers it.
// ---
use core::ops::{Deref, DerefMut};

struct W<T>(T);

impl<T> Deref for W<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for W<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

fn main() {
    let mut w = W(5u8);
    *w = 7;
    println!("{}", *w);
}
