// A value that is not a reference to an implementor cannot become a trait
// object: only `&T`, `&mut T` and `Box<T>` of a type with an `impl` in scope are
// unsized, and an integer is none of them. rustc reports the coercion as E0308,
// and so does this build — a wrong type in a `dyn` position is a type error, not
// something the backend is handed and cannot build a table for.
trait Shape {
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

impl Shape for Square {
    fn area(&self) -> i64 {
        self.side * self.side
    }
}

fn main() {
    let bad: &dyn Shape = 5;
    println!("{}", 1);
}
