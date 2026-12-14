// kind = "refuse"
// code = "BUSTY002"
// phrase = "a trait `impl` for Box<{type parameter}>"
// stdout = "42\n"
// exit = 0
//
// `impl<T: Mk> Mk for Box<T>` stays refused, and the reason is not that the header
// cannot be read: it is that a call on an open box does not select this block's
// method at all. Unrefused, `Box::new(Val(3)).mk()` answered `3` — the *pointee's*
// method, reached through the box's own deref — where rustc runs the box's impl and
// prints `42`. A silently wrong program, which is the one outcome worse than a
// refusal; the `stdout` line here is what rustc does with it.
// ---
trait Mk {
    fn mk(&self) -> i64;
}

struct Val(i64);

impl Mk for Val {
    fn mk(&self) -> i64 {
        self.0
    }
}

impl<T: Mk> Mk for Box<T> {
    fn mk(&self) -> i64 {
        42
    }
}

fn main() {
    let b = Box::new(Val(3));
    println!("{}", b.mk());
}
