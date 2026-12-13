// kind = "error"
// code = "E0277"
//
// The negative half of a clause on a concrete type: the trait exists and nothing
// implements it for `i64`, so the declaration itself is ill-formed — nothing has
// to call it — and the verdict is the code rustc gives the same source.
// ---
trait Grow {
    fn grow(&self) -> i64;
}

fn seven() -> i64
where
    i64: Grow,
{
    7
}

fn main() {
    println!("{}", seven());
}
