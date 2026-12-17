// kind = "pass"
// stdout = "42 42\n"
// exit = 0
//
// `impl<T: Show> Show for &T` answered nothing before this case: the matcher that
// pairs an impl's written `&T` with a subject read only a `Ty::Ref` — a reference
// to a struct — so the two reference shapes a program actually writes, `&i64` (a
// primitive reference) and `&P` (a reference to a type parameter, which is what
// `let r = &n; ask(r)` hands over), never met it. Both are one line of `main`, and
// the second one was refused while the first was not.
// ---
trait Show {
    fn show(&self) -> i64;
}

impl Show for i64 {
    fn show(&self) -> i64 {
        *self
    }
}

impl<T: Show> Show for &T {
    fn show(&self) -> i64 {
        (**self).show()
    }
}

fn ask<U: Show>(x: U) -> i64 {
    x.show()
}

fn main() {
    let n = 42i64;
    let r = &n;
    println!("{} {}", ask(&n), ask(r));
}
