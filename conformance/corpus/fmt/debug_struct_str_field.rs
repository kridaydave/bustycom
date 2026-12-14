// kind = "pass"
// stdout = "Sym { sym: \"abc\" }\n"
// exit = 0
//
// `DebugStruct::field` over a `&str`-valued field: `field("sym", &self.sym)`
// spells `&&str`, and the value formats through `T: Debug`. A `&str` is the
// two-word pair here, so the borrow is a thin pointer to that pair and the
// formatter reads it back whole. This used to compile and fault — the borrow was
// one word over the pair's address, and the length was read from the stack word
// beside it — and was then refused by name; it now prints rustc's bytes.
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
