// kind = "pass"
// stdout = "41 7\n"
// exit = 0
//
// `Deref::Target` may name the unsized trait object type itself, and the method
// it hands back is a reference to that object: an associated `Target` bound to
// `dyn Greet`, with `fn deref(&self) -> &Self::Target`. That is how `anyhow` reaches the standard
// error behind its own `Error` wrapper, and before this row the alias was refused
// at the binding, so the crate never got as far as its `Deref` body.
//
// The two numbers are the object's own method read through the reference the
// deref answered, once through `&*wrapper` and once through a `&dyn` written by
// hand, so a `Target` that resolved to the wrong row would print a different
// field rather than nothing.
// ---
trait Greet {
    fn greet(&self) -> i64;
}

struct Inner {
    n: i64,
}

impl Greet for Inner {
    fn greet(&self) -> i64 {
        self.n + 1
    }
}

struct Wrapper {
    inner: Inner,
}

impl core::ops::Deref for Wrapper {
    type Target = dyn Greet;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

fn main() {
    let w = Wrapper { inner: Inner { n: 40 } };
    let through: &dyn Greet = &*w;
    let written: &dyn Greet = &Inner { n: 6 };
    println!("{} {}", through.greet(), written.greet());
}
