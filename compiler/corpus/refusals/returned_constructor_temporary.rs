// A constructor call is promoted to `'static` only when every operand is a
// constant: `&Concrete(1)` lives in read-only data and may be handed back, while
// `&Concrete(x)` is a temporary the statement owns. Returning it is rustc's
// E0515 — the caller would read a frame that is gone — and reaching it through a
// trait object does not change where the value lives.
trait Show {
    fn show(&self) -> i64;
}

struct Concrete(i64);

impl Show for Concrete {
    fn show(&self) -> i64 {
        self.0 + 1
    }
}

fn make(x: i64) -> &'static dyn Show {
    &Concrete(x)
}

fn main() {
    println!("{}", make(1).show());
}
