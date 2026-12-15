// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// A module that re-exports a `#[macro_export]` macro under a new name —
// `pub(crate) use crate::named as other;` — and an import of the alias from the
// crate root. The macro is written in the crate root's macro namespace whatever
// module its text sits in, the alias is a second name in the re-exporting module's,
// and the `use` walks the module path: two hops, one import.
// ---
#[macro_export]
macro_rules! named {
    () => {
        6
    };
}

mod facade {
    pub(crate) use crate::named as other;
}

use crate::facade::other;

fn main() {
    println!("{}", other!());
}
