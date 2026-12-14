// kind = "pass"
// stdout = "2 6 4\n11\n"
// exit = 0
//
// A `use` that names a macro binds the macro — the shape anyhow's own crate root
// writes as `pub use anyhow as format_err;`, which imports the `anyhow!` arms under
// a second name. rustc's rules, all four exercised here: an import is scoped to the
// module that writes it whatever order the file puts the `use` in, so `alias!` is
// callable above the line that binds it; it reaches no module *below* that one, so
// a call in a child module is `cannot find macro` and is not written here; a
// `#[macro_export]` macro is a crate-root name whichever file defines it, so
// `crate::named` and a bare `named` both name it; and a plain `macro_rules!` is a
// name in its own module, so `use local as other;` aliases it too.
//
// `crate::named!(3)` is the path form that already compiled before the alias was
// understood, and it stays in the program so a fix that shadowed the root export
// would show here rather than pass.
// ---
#[macro_export]
macro_rules! named {
    ($e:expr) => {
        $e + 1
    };
}

macro_rules! local {
    ($e:expr) => {
        $e * 2
    };
}

pub use named as alias;

use local as other;

mod nested {
    pub use crate::named as inner;

    pub fn through_inner() -> u8 {
        inner!(10)
    }
}

fn main() {
    println!("{} {} {}", alias!(1), other!(3), crate::named!(3));
    println!("{}", nested::through_inner());
}
