// kind = "pass"
// stdout = "7\n5\n"
// exit = 0
//
// A struct whose bounds are written in a `where` clause rather than in the
// parameter list: `where T: Show` constrains `T` exactly as `<T: Show>` does, so
// the bound is in the parameter row, a field of that type reads it, a `Pair` of
// two such parameters carries both, and a function bounded the same way accepts
// the instantiation and calls through the bound.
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
    T: Show,
{
    v: T,
}

struct Pair<T, U>
where
    T: Show,
    U: Show,
{
    a: T,
    b: U,
}

fn total<T: Show, U: Show>(p: &Pair<T, U>) -> i64 {
    p.a.show() + p.b.show()
}

fn main() {
    let w = Wrap { v: 7i64 };
    println!("{}", w.v.show());
    let p = Pair { a: 2i64, b: 3i64 };
    println!("{}", total(&p));
}
