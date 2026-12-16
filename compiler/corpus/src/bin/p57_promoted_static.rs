// A reference to a value built only from literals is **promoted**: rustc places
// the value in read-only data rather than in the frame, so the reference outlives
// the call that made it. Const promotion is the rule that makes
// `fn made() -> &'static dyn Show { &Concrete(1) }` legal while `&Concrete(x)` is
// E0515, and this program is the promoted half: three constructors handed back as
// `'static` objects — a tuple struct, a unit struct and a named-field struct — and
// a promoted binding in `main` read twice, because a promoted `'static` is only
// worth anything if it is still there when it is read again.
trait Show {
    fn show(&self) -> i64;
}

struct Concrete(i64);

impl Show for Concrete {
    fn show(&self) -> i64 {
        self.0 + 1
    }
}

struct Unit;

impl Show for Unit {
    fn show(&self) -> i64 {
        42
    }
}

struct Pair {
    a: i64,
    b: i64,
}

impl Show for Pair {
    fn show(&self) -> i64 {
        self.a * 10 + self.b
    }
}

fn made() -> &'static dyn Show {
    &Concrete(1)
}

fn unit() -> &'static dyn Show {
    &Unit
}

fn negated() -> &'static dyn Show {
    &Concrete(-4)
}

fn literal() -> &'static dyn Show {
    &Pair { a: 7, b: 5 }
}

fn main() {
    let first = made();
    let second = made();
    println!("{} {} {}", first.show(), second.show(), unit().show());
    println!("{} {}", negated().show(), literal().show());
    let point: &'static Pair = &Pair { a: 3, b: 9 };
    println!("{} {} {}", point.a, point.b, point.show());
}
