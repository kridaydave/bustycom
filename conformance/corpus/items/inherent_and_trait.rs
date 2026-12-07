// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// An inherent method and a trait method of one name on one type are two items, not
// a duplicate: the inherent one is what a call reaches.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Wrap<T> {
    v: T,
}

impl<T> Wrap<T> {
    fn show(&self) -> i64 {
        1
    }
}

impl Show for Wrap<i64> {
    fn show(&self) -> i64 {
        2
    }
}

fn main() {
    let w: Wrap<i64> = Wrap { v: 5 };
    println!("{}", w.show());
}
