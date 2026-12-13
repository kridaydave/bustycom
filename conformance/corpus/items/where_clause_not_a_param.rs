// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// A `where` clause whose subject is a type written outright rather than a
// parameter of the item. rustc checks the predicate where the type is named —
// `i64: Show` holds here — and this build now reads the subject as the type it
// names and judges it there too, once the crate's impls are registered.
// ---
trait Show {
    fn show(&self) -> i64;
}

impl Show for i64 {
    fn show(&self) -> i64 {
        *self
    }
}

struct Wrap<T>
where
    i64: Show,
{
    v: T,
}

fn main() {
    println!("{}", Wrap { v: 1 }.v);
}
