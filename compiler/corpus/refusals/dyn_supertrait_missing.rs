// `Shape: Named` is a supertrait, so a `dyn Shape` table holds `Named::name`
// beside `Shape`'s own methods. A concrete type that implements `Shape` and not
// `Named` leaves that slot with nothing to name, so the object is refused —
// rustc refuses the same program at the `impl` that skipped the supertrait,
// under the same code.
trait Named {
    fn name(&self) -> i64;
}

trait Shape: Named {
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

impl Shape for Square {
    fn area(&self) -> i64 {
        self.side * self.side
    }
}

fn main() {
    let a = Square { side: 2 };
    let object: &dyn Shape = &a;
    println!("{}", object.area());
}
