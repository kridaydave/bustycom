// kind = "pass"
// stdout = "1,22\nn=5;6\n"
// exit = 0
//
// `write!` is `write_fmt`, and its value is `fmt::Result`: a `fmt` body ends in
// `Ok(())` and propagates a failing write with `?`, exactly as rustc's does. The
// discarded spelling writes the same bytes and drops the value.
// ---
use core::fmt::{self, Display};

struct Pair {
    a: i64,
    b: i64,
}

impl Display for Pair {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{},{}", self.a, self.b)?;
        Ok(())
    }
}

struct Tally {
    n: i64,
}

impl Display for Tally {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let _ = write!(f, "n={}", self.n);
        write!(f, ";{}", self.n + 1)?;
        Ok(())
    }
}

fn main() {
    println!("{}", Pair { a: 1, b: 22 });
    println!("{}", Tally { n: 5 });
}
