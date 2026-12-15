// kind = "pass"
// stdout = "3 4\n"
// exit = 0
//
// A module that re-exports its own macros under second names:
// `pub(crate) use mac as other;` is how a crate gives a `macro_rules!` a name the
// rest of the crate imports, and `use crate::m::other;` is that reading. Neither
// macro is `#[macro_export]`ed, so the module's macro namespace is the only place
// the names live, and the import reaches it through the module path rather than
// textually: `mod m` is written after the `use` that names it and after the
// `fn main` that calls it.
// ---
use crate::m::other;
use crate::m::{renamed};

fn main() {
    println!("{} {}", other!(), renamed!());
}

mod m {
    macro_rules! mac {
        () => {
            3
        };
    }
    macro_rules! second {
        () => {
            4
        };
    }
    pub(crate) use mac as other;
    pub(crate) use second as renamed;
}
