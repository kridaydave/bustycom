// kind = "pass"
// stdout = "Pair(3, -4)\nOne(false)\nMarker\n"
// exit = 0
//
// `Formatter::debug_tuple`, `DebugTuple::field` and `DebugTuple::finish`:
// `Name(a, b)` with the fields in the order they were written, and the bare name
// when the tuple wrote none.
// ---
use core::fmt::{self, Debug};

struct Pair(i64, i64);

impl Debug for Pair {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut t = f.debug_tuple("Pair");
        t.field(&self.0);
        t.field(&self.1);
        t.finish()
    }
}

struct One(bool);

impl Debug for One {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_tuple("One").field(&self.0).finish()
    }
}

struct Marker;

impl Debug for Marker {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_tuple("Marker").finish()
    }
}

fn main() {
    println!("{:?}", Pair(3, -4));
    println!("{:?}", One(false));
    println!("{:?}", Marker);
}
