// kind = "pass"
// stdout = "9\n10\n"
// exit = 0
//
// One trait, two impls, and method dispatch through a `&self` receiver: the call
// runs the impl the receiver's type selects.
// ---
trait Area {
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

struct Rect {
    w: i64,
    h: i64,
}

impl Area for Square {
    fn area(&self) -> i64 {
        self.side * self.side
    }
}

impl Area for Rect {
    fn area(&self) -> i64 {
        self.w * self.h
    }
}

fn main() {
    let s = Square { side: 3 };
    let r = Rect { w: 2, h: 5 };
    println!("{}", s.area());
    println!("{}", r.area());
}
