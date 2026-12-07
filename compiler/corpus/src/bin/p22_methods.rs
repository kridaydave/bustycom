// Inherent methods: `self`, `&self`, `&mut self`, an associated function, and
// method-call syntax.
struct Counter {
    value: i32,
}

impl Counter {
    fn new() -> Counter {
        Counter { value: 0 }
    }

    fn bump(&mut self) {
        self.value = self.value + 1;
    }

    fn get(&self) -> i32 {
        self.value
    }

    fn into_double(self) -> i32 {
        self.value * 2
    }
}

impl Point {
    fn origin() -> Point {
        Point { x: 0, y: 0 }
    }

    fn moved(&self, dx: i32, dy: i32) -> Point {
        Point { x: self.x + dx, y: self.y + dy }
    }

    fn norm2(&self) -> i32 {
        self.x * self.x + self.y * self.y
    }
}

struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let mut c = Counter::new();
    c.bump();
    c.bump();
    c.bump();
    println!("{}", c.get());
    println!("{}", c.into_double());

    let p = Point::origin();
    let q = p.moved(2, 3);
    println!("{} {}", q.x, q.y);
    println!("{}", p.norm2());
    println!("{}", q.norm2());
}
