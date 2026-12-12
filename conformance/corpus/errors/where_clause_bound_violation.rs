// kind = "error"
// code = "E0277"
//
// A `where` clause on a struct is a bound on its instantiation, not a comment on
// the declaration: a field whose type does not implement the named trait breaks
// the bound where the value is built, with the code rustc gives it.
// ---
trait Show {
    fn show(&self) -> i64;
}

impl Show for i64 {
    fn show(&self) -> i64 {
        *self
    }
}

struct Secret {
    v: i64,
}

struct Wrap<T>
where
    T: Show,
{
    v: T,
}

fn main() {
    let w = Wrap { v: Secret { v: 1 } };
    println!("{}", w.v.v);
}
