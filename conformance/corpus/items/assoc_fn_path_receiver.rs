// kind = "pass"
// stdout = "5 5 12 5 8\n"
// exit = 0
//
// A method named through its **type's path**, whose first argument is the
// receiver: `Counter::bump(&mut c, 4)` is `c.bump(4)` spelled the way a macro
// writes it. rustc resolves the qualifier in the type namespace and binds the
// method's `self` to the first argument, so the call carries one more argument
// than the method's own list.
//
// The row is built so each answer can fail alone: the `&mut` write is read back
// through the binding (a dispatch to a copy prints the old value), the `&self`
// read through the same path sees that write, `Counter::scale` is an associated
// function that is not a method and must keep resolving as the item it is, and
// `Counter::consume(c)` takes its argument **by value** with no receiver at all —
// the shape a receiver-hungry guard gets wrong by committing to a method that does
// not exist. `Counter::value(&Counter { n: 8 })` is a temporary receiver, which
// rustc accepts for the statement.
// ---
struct Counter {
    n: i64,
}

impl Counter {
    fn bump(&mut self, by: i64) {
        self.n = self.n + by;
    }

    fn get(&self) -> i64 {
        self.n
    }

    fn scale(value: i64) -> i64 {
        value * 3
    }

    fn consume(c: Counter) -> i64 {
        c.n
    }

    fn value(c: &Counter) -> i64 {
        c.n
    }
}

fn main() {
    let mut c = Counter { n: 1 };
    Counter::bump(&mut c, 4);
    println!(
        "{} {} {} {} {}",
        Counter::get(&c),
        c.n,
        Counter::scale(4),
        Counter::consume(Counter { n: 5 }),
        Counter::value(&Counter { n: 8 })
    );
}
