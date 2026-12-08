// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// A `dyn Trait` object: the fat pointer is the shape a slice already is, so the
// second word is a table instead of a length rather than a new object layout. The
// dispatch reads the receiver's own table, so nothing here names `Square`.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Square {
    side: i64,
}

impl Show for Square {
    fn show(&self) -> i64 {
        self.side * self.side
    }
}

fn render(value: &dyn Show) -> i64 {
    value.show()
}

fn main() {
    let square = Square { side: 3 };
    println!("{}", render(&square));
}
