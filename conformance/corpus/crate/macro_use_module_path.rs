// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `use crate::m::mac;` — the 2018 form that reaches a `macro_rules!` through the
// module that writes it. A macro is a name in the macro namespace of its own
// module, so the import binds no item and the invocation is answered by name; the
// module does not have to be written first, because module scope is not textual
// scope. `pub(crate) use mac;` is what makes the name path-addressable at all:
// delete that line and rustc answers `E0432 unresolved import crate::m::mac`, which
// `crate/macro_import_without_reexport` pins as its own case.
// ---
use crate::m::mac;

fn main() {
    println!("{}", mac!());
}

mod m {
    macro_rules! mac {
        () => {
            2
        };
    }
    pub(crate) use mac;
}
