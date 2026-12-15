// kind = "error"
// code = "E0432"
// ---
// A `macro_rules!` a module *writes* is not path-addressable through that module:
// `use crate::m::mac;` needs a re-export (`pub(crate) use mac;`) to have something
// to name, and without one rustc reports the import unresolved rather than finding
// the definition. The same holds for a plain macro at the crate root
// (`use crate::root;`), which is why this case pins the rule and not one site.
mod m {
    macro_rules! mac {
        () => {
            7
        };
    }
}

use crate::m::mac;

fn main() {
    println!("{}", mac!());
}
