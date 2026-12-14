// kind = "pass"
// stdout = "unit 3\n"
// exit = 0
//
// A unit variant a glob brought into scope is a pattern as well as a value: the
// bare name resolves to the variant before it can be read as a binding, so the
// arm matches on the tag instead of swallowing every value (rustc's E0170 is
// reserved for the binding a name that resolves to no variant makes).
// ---
mod a {
    pub enum E {
        Unit,
        Tuple(i64),
    }
}

use crate::a::E::*;

fn main() {
    let unit = Unit;
    let n = match unit {
        Unit => 1,
        Tuple(_) => 0,
    };
    let other = Tuple(3);
    let m = match other {
        Unit => 0,
        Tuple(v) => v - 1,
    };
    println!("unit {}", n + m);
}
