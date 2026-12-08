//! `core::fmt`: `Display` and `Debug` on a user type, driven through `println!`'s
//! `{}` and `{:?}`, the literal braces of a format string, `format!` into a
//! `String`, and `eprintln!` off stdout.
//!
//! The trait is implemented the way the surface asks: `fmt(&self, &mut Formatter)`
//! writes through `write!` and `Formatter::write_str`, and ends with the nominal
//! `fmt::Result::Ok(())`. The two impls of one type is the point of the case — the
//! placeholder, not the method name, selects which one runs.

use core::fmt::{self, Debug, Display};

struct Point {
    x: i64,
    y: i64,
}

impl Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y);
        fmt::Result::Ok(())
    }
}

impl Debug for Point {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Point");
        write!(f, "({:?}, {:?})", self.x, self.y);
        fmt::Result::Ok(())
    }
}

fn main() {
    let p = Point { x: 3, y: 4 };
    println!("{} {:?}", p, p);
    println!("escaped braces: {{}} and {}", 5);
    let s = format!("[{}]", p);
    println!("{}", s);
    eprintln!("stderr line {}", 1);
}
