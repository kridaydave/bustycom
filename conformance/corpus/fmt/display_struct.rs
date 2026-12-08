// kind = "pass"
// stdout = "(3, 4)\nagain (3, 4)\n"
// exit = 0
//
// `Display` on a user type: `fmt(&self, &mut Formatter)` writes through `write!`,
// and a value is formatted twice because formatting borrows it rather than moving
// it.
// ---
use core::fmt::{self, Display};

struct Point {
    x: i64,
    y: i64,
}

impl Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y);
        core::fmt::Result::Ok(())
    }
}

fn main() {
    let p = Point { x: 3, y: 4 };
    println!("{}", p);
    println!("again {}", p);
}
