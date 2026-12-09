// kind = "error"
// code = "E0271"
//
// An associated-type binding the instantiation does not have: `Feed2` implements
// the feed trait with a `bool` item, and the call asks for an `i64` one. rustc's
// code for resolving a binding is E0271, and the message names both types.
// ---
trait Feed {
    type Item;
    fn amount(&self) -> i64;
}

struct Feed1 {
    v: i64,
}

struct Feed2 {
    v: i64,
}

impl Feed for Feed1 {
    type Item = i64;
    fn amount(&self) -> i64 {
        self.v
    }
}

impl Feed for Feed2 {
    type Item = bool;
    fn amount(&self) -> i64 {
        self.v
    }
}

fn count<F>(f: F) -> i64
where
    F: Feed<Item = i64>,
{
    f.amount() + 1
}

fn main() {
    let a = Feed1 { v: 5 };
    println!("{}", count(a));
    let wrong = Feed2 { v: 1 };
    println!("{}", count(wrong));
}
