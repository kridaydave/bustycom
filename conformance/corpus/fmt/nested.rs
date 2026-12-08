// kind = "pass"
// stdout = "o(i9,true)\n"
// exit = 0
//
// `{}` of a field that has its own `Display` impl: the dispatch goes one level
// down, and the outer impl's `write!` names the inner value.
// ---
use core::fmt::{self, Display};

struct Inner {
    v: i64,
}

impl Display for Inner {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "i{}", self.v);
        core::fmt::Result::Ok(())
    }
}

struct Outer {
    inner: Inner,
    tag: bool,
}

impl Display for Outer {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "o({},{})", self.inner, self.tag);
        core::fmt::Result::Ok(())
    }
}

fn main() {
    let o = Outer { inner: Inner { v: 9 }, tag: true };
    println!("{}", o);
}
