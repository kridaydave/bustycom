// Generic structs and an enum, a generic function whose bound is checked, a
// trait and its implementations, method dispatch with an inherent method
// outranking nothing but co-existing with a trait's, an associated function, an
// associated constant and `Self`.
struct Pair<T> {
    a: T,
    b: T,
}

struct Meter {
    mm: i64,
}

struct Litre {
    ml: i64,
}

enum Slot<T> {
    Filled(T),
    Empty,
}

trait Show {
    fn show(&self) -> i64;
}

trait Zero {
    fn zero() -> i64;
}

impl<T> Pair<T> {
    const WIDTH: i64 = 2;

    fn new(a: T, b: T) -> Self {
        Self { a: a, b: b }
    }

    fn width(&self) -> i64 {
        Self::WIDTH
    }

    fn second(self) -> T {
        self.b
    }
}

impl Pair<i64> {
    fn first(&self) -> i64 {
        self.a
    }
}

impl Slot<i64> {
    fn value(self) -> i64 {
        match self {
            Slot::Filled(n) => n,
            Slot::Empty => 0,
        }
    }
}

impl Show for Pair<i64> {
    fn show(&self) -> i64 {
        self.a * 10 + self.b * Self::WIDTH
    }
}

impl Show for Meter {
    fn show(&self) -> i64 {
        self.mm
    }
}

impl Show for Litre {
    fn show(&self) -> i64 {
        self.ml * 1000
    }
}

impl Zero for Meter {
    fn zero() -> i64 {
        0
    }
}

fn doubled<T: Show>(value: &T) -> i64 {
    value.show() + value.show()
}

fn pick<A: Show, B: Show>(first: bool, a: A, b: B) -> i64 {
    if first {
        a.show()
    } else {
        b.show()
    }
}

fn main() {
    let p = Pair::new(3, 4);
    println!("{}", p.first());
    println!("{}", p.show());
    println!("{}", p.width());
    println!("{}", doubled(&p));

    let m = Meter { mm: 250 };
    let l = Litre { ml: 2 };
    println!("{}", doubled(&m));
    println!("{}", doubled(&l));
    println!("{}", pick(true, Meter { mm: 5 }, Litre { ml: 5 }));
    println!("{}", pick(false, Meter { mm: 5 }, Litre { ml: 5 }));
    println!("{}", Meter::zero());

    let slot = Slot::Filled(9);
    println!("{}", slot.value());
    let empty: Slot<i64> = Slot::Empty;
    println!("{}", empty.value());

    let q = Pair::new(7, 8);
    println!("{}", q.second());
}
