// kind = "error"
// code = "E0201"
//
// One name given to two item kinds inside one impl block: `type Unit` beside
// `fn Unit`, which rustc reads as `duplicate definitions with name `Unit`` and
// blames the second one. Not a member question — the name is a member, twice.
// ---
trait Shape {
    type Unit;
    fn area(&self) -> i64;
}

struct Box2 {
    side: i64,
}

impl Shape for Box2 {
    type Unit = i64;

    fn area(&self) -> i64 {
        self.side
    }

    fn Unit() -> i64 {
        1
    }
}

fn main() {
    let b = Box2 { side: 2 };
    println!("{}", b.area());
}
