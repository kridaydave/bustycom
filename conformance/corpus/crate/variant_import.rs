// kind = "pass"
// stdout = "7 5 9\n"
// exit = 0
//
// A `use` that names one variant binds what a glob of the enum would: a tuple
// variant is a constructor, a unit variant is a value, and a struct variant is a
// literal and a pattern, all under the bare name the import gives them.
// ---
mod a {
    pub enum E {
        Unit,
        Tuple(i64),
        Tagged {
            mark: i64,
        },
    }
}

use crate::a::E::Tagged;
use crate::a::E::Tuple;
use crate::a::E::Unit;

fn main() {
    let t = Tuple(7);
    let v = match t {
        Tuple(n) => n,
        _ => 0,
    };
    let tagged = Tagged { mark: 5 };
    let mark = match tagged {
        Tagged { mark } => mark,
        _ => 0,
    };
    let u = Unit;
    let nine = match u {
        Unit => 9,
        _ => 0,
    };
    println!("{} {} {}", v, mark, nine);
}
