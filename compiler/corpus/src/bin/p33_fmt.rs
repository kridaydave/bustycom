//! `core::fmt`: `Display` and `Debug` on a user type, driven through `println!`'s
//! `{}` and `{:?}`, the literal braces of a format string, `format!` into a
//! `String` (raw through `{}`, quoted through `{:?}`), the escapes a `{:?}` puts
//! on a `str` with a NUL and control bytes, and `eprintln!` off stdout.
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
    // `{}` writes a `String`'s bytes and `{:?}` quotes them: the same value, two
    // leaves, and a `{:?}` that printed the buffer raw would print the two lines
    // below identically.
    println!("{}", format!("ab"));
    println!("{:?}", format!("ab"));
    // A `str`'s debug form escapes a NUL and every other control byte, which is
    // the shape a runtime escaper that only knew `\n`/`\t`/`\r` got wrong.
    println!("{:?}", "one\0two\u{1}three\u{7f}");
    eprintln!("stderr line {}", 1);
}
