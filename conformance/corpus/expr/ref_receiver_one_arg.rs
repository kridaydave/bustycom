// kind = "pass"
// stdout = "5\ndrop p\n"
// exit = 0
//
// A `&self` method that takes one argument is an ordinary borrow of its receiver,
// not a pointer-offset call whose read consumes it. `p.add(3)` marked `p` moved on
// the way to finding out it is not a `*const T`, and the call then reported E0382
// on a program rustc compiles. The destructor's line pins that the receiver is
// still the binding's to drop, in rustc's order.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct P {
    d: D,
    n: i64,
}

impl P {
    fn add(&self, x: i64) -> i64 {
        self.n + x
    }
}

fn main() {
    let p = P { d: D("p"), n: 2 };
    println!("{}", p.add(3));
}
