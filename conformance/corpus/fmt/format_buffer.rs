// kind = "pass"
// stdout = "<1:2>\nn=10\n\"buffer\"\nbuffered \"raw\\u{1}\"\n"
// exit = 0
//
// `format!` builds a `String` in memory and `{}` of that `String` writes its bytes
// back out, so a formatted value survives past the macro that made it. `{:?}` of
// the same `String` quotes it instead of writing it raw, and a `str` holding a
// NUL and a control byte is escaped the way rustc escapes it.
// ---
use core::fmt::{self, Display};

struct Pair {
    a: i64,
    b: i64,
}

impl Display for Pair {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.a, self.b);
        core::fmt::Result::Ok(())
    }
}

fn main() {
    let p = Pair { a: 1, b: 2 };
    let s = format!("<{}>", p);
    println!("{}", s);
    println!("{}", format!("n={}", 10));
    println!("{:?}", format!("buffer"));
    println!("buffered {:?}", "raw\u{1}");
}
