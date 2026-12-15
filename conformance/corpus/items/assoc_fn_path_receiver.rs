// kind = "pass"
// stdout = "5 5 12\n"
// exit = 0
//
// A method named through its **type's path**, whose first argument is the
// receiver: `Counter::bump(&mut c, 4)` is `c.bump(4)` spelled the way a macro
// writes it. rustc resolves the qualifier in the type namespace and binds the
// method's `self` to the first argument, so the call carries one more argument
// than the method's own list.
//
// Three things make the row able to fail: the `&mut` method's write is read back
// through the binding (a build that dispatched to a copy prints the old value), the
// `&self` method through the same path reads that write, and the third line calls an
// associated function that is not a method at all (`Counter::scale`), which must keep
// resolving as the free item it is.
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
}

fn main() {
    let mut c = Counter { n: 1 };
    Counter::bump(&mut c, 4);
    println!("{} {} {}", Counter::get(&c), c.n, Counter::scale(4));
}
