// kind = "refuse"
// code = "BUSTY002"
// stdout = "Sym { sym: \"abc\" }\n"
// exit = 0
//
// `DebugStruct::field` over a `&str`-valued field. rustc takes the value as
// `&dyn Debug` and prints `Sym { sym: "abc" }`; this build has no reference-to-trait-
// object coercion and takes it through a `T: Debug` parameter instead, so the call
// would have to spell `&&str`. That shape used to compile and read the length out of
// a stack word — it printed garbage or faulted with nothing said at compile time —
// and is now refused by name.
// ---
use core::fmt::{self, Debug};

struct Sym {
    sym: &'static str,
}

impl Debug for Sym {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Sym").field("sym", &self.sym).finish()
    }
}

fn main() {
    println!("{:?}", Sym { sym: "abc" });
}
