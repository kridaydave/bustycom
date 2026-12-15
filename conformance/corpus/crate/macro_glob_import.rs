// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `use crate::m::*;` is a glob over a module's macro namespace as well as its items:
// every name `m` re-exports arrives, so the call is the re-exported `mac`. What a
// glob does *not* bring in is a macro `m` writes and keeps to itself — that name is
// not addressable at all, and `crate/macro_import_without_reexport` pins the
// refusal.
// ---
mod m {
    macro_rules! mac {
        () => {
            3
        };
    }
    pub(crate) use mac;
}

use crate::m::*;

fn main() {
    println!("{}", mac!());
}
