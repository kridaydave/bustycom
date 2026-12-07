// kind = "error"
// code = "E0277"
//
// The bound is checked at the call site, so a function whose body never uses the
// bound still refuses an argument that does not satisfy it.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Wrap<T> {
    v: T,
}

impl Show for Wrap<i64> {
    fn show(&self) -> i64 {
        self.v
    }
}

fn need<T: Show>(_x: T) -> i64 {
    5
}

fn main() {
    let w: Wrap<bool> = Wrap { v: true };
    println!("{}", need(w));
}
