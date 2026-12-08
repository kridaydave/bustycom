// kind = "pass"
// stdout = "5 5\n"
// exit = 0
//
// A glob of an `enum` brings its variants in: a tuple variant is a constructor
// and a unit variant a value, both under their bare names.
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

use crate::a::E::*;

fn main() {
    let t = Tuple(5);
    let v = match t {
        Tuple(n) => n,
        _ => 0,
    };
    let tagged = Tagged { mark: 5 };
    let mark = match tagged {
        Tagged { mark } => mark,
        _ => 0,
    };
    println!("{} {}", v, mark);
    let u = Unit;
    let _u = u;
}
