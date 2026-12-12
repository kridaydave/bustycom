// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// A `where` clause whose subject is a type written outright rather than a
// parameter of the item: rustc checks the predicate where the type is named and
// this build has no row to fold it into, so the clause is refused by name rather
// than dropped.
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
