// kind = "pass"
// stdout = "3\n1\n"
// exit = 0
//
// One trait implemented twice for two instantiations of one generic type: two
// impls that can never describe the same type, so neither conflicts, and each
// dispatch picks its own.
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

impl Show for Wrap<bool> {
    fn show(&self) -> i64 {
        if self.v {
            1
        } else {
            0
        }
    }
}

fn main() {
    let a: Wrap<i64> = Wrap { v: 3 };
    println!("{}", a.show());
    let b: Wrap<bool> = Wrap { v: true };
    println!("{}", b.show());
}
