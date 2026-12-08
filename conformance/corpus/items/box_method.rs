// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// A method through a box: the receiver is the value on the heap, so `&self` and
// `&mut self` borrow through one dereference level.
// ---
struct Point {
    x: i64,
    y: i64,
}

impl Point {
    fn sum(&self) -> i64 {
        self.x + self.y
    }

    fn bump(&mut self) {
        self.x = self.x + 1;
    }
}

fn main() {
    let mut b = Box::new(Point { x: 1, y: 2 });
    b.bump();
    println!("{}", b.sum());
}
