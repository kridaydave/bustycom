// kind = "pass"
// stdout = "5\n0\n"
// exit = 0
//
// An enum whose bound is written in a `where` clause: the clause folds into the
// parameter row the same way, so a variant carrying `T` and a `match` arm that
// calls through the bound are judged against it.
// ---
trait Show {
    fn show(&self) -> i64;
}

impl Show for i64 {
    fn show(&self) -> i64 {
        *self
    }
}

enum Held<T>
where
    T: Show,
{
    Empty,
    One(T),
}

fn amount<T: Show>(h: &Held<T>) -> i64 {
    match h {
        Held::Empty => 0,
        Held::One(v) => v.show(),
    }
}

fn main() {
    let a: Held<i64> = Held::One(5);
    println!("{}", amount(&a));
    let b: Held<i64> = Held::Empty;
    println!("{}", amount(&b));
}
