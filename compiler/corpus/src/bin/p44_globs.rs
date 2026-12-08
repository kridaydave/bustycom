// Glob imports: `use path::*` brings a module's visible names into scope, an
// explicit `use` and a local item shadow a glob, two globs naming one thing are
// one binding, two globs naming different things are an error only where the name
// is *used*, a glob of an `enum` brings its variants in, a glob inside a function
// body belongs to that block, and a prelude module re-exports through a glob of
// its own.

mod math {
    pub const BASE: i64 = 10;

    pub fn double(x: i64) -> i64 {
        x * 2
    }

    pub fn triple(x: i64) -> i64 {
        x * 3
    }

    pub struct Pair {
        pub left: i64,
        pub right: i64,
    }

    pub mod deep {
        pub fn bump(x: i64) -> i64 {
            x + 1
        }
    }

    pub enum Sign {
        Pos,
        Neg(i64),
        Tagged {
            mark: i64,
        },
    }
}

mod other {
    pub fn double(x: i64) -> i64 {
        x * 20
    }

    pub fn quadruple(x: i64) -> i64 {
        x * 4
    }
}

// A prelude-style module: its own item beside the names it re-exports with a glob.
mod prelude {
    pub use crate::math::*;

    pub fn zero() -> i64 {
        0
    }
}

// Two globs bring `double`, and it is never named at the crate root: an ambiguity
// is an error only where the name is used.
use crate::math::*;
use crate::other::*;
use crate::other::double as twice;
use crate::math::deep::bump;

// A local item shadows a glob of the same name, whichever order they are written.
fn triple(x: i64) -> i64 {
    x * 30
}

fn main() {
    println!("{}", twice(3));
    println!("{}", quadruple(3));
    println!("{}", triple(3));
    println!("{}", BASE);
    println!("{}", bump(1));
    let p = Pair { left: 1, right: 2 };
    println!("{} {}", p.left, p.right);
    // A module a glob brought in is reachable through the name it arrived under.
    println!("{}", deep::bump(4));

    {
        // An explicit `use` inside a block beats the globs around it.
        use crate::other::double;
        println!("{}", double(3));
    }

    {
        // A glob inside a function body brings names into that block, and the
        // block's own glob is the innermost scope.
        use crate::other::*;
        println!("{}", double(3));
    }

    {
        // A glob of an `enum` brings its variants in: a unit variant is a value
        // and a tuple variant is a constructor.
        use crate::math::Sign::*;
        let neg = Neg(7);
        let v = match neg {
            Neg(x) => x,
            _ => 0,
        };
        println!("{}", v);
        let pos = Pos;
        let _pos = pos;
        // A struct variant a glob brought in is a literal and a pattern of its own.
        let tagged = Tagged { mark: 5 };
        let mark = match tagged {
            Tagged { mark } => mark,
            _ => 0,
        };
        println!("{}", mark);
    }

    {
        // A prelude module reached through a glob: the names it re-exported and
        // the one it declares itself. Its `triple` shadows the crate root's.
        use crate::prelude::*;
        println!("{} {}", zero(), triple(1));
    }
}
