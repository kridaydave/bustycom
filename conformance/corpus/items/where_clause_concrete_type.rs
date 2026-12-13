// kind = "pass"
// stdout = "1\n7\n"
// exit = 0
//
// A `where` clause whose subject is a type written outright: rustc settles
// `i64: Show` where the clause is, not where the item is used, and so does this
// build. The bound is a promise about no parameter, so nothing but the crate's
// own impls can answer it — and they are all registered by the time it is judged.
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

fn seven() -> i64
where
    i64: Show,
{
    7i64.show()
}

fn main() {
    println!("{}", Wrap { v: 1 }.v);
    println!("{}", seven());
}
