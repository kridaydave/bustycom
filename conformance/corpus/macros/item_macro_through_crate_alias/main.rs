// kind = "pass"
// stdout = "21 21\n8\n"
// exit = 0
// notes = "an item-position `macro_rules!` invocation inside an `impl`, reached through `extern crate ... as ...` and a chain of three exported macros"
//
// `serde_json` writes `extern crate serde_core as serde;` and then
// `use serde::forward_to_deserialize_any;`, which is a `use` whose first segment
// is not the dependency's own name: the rename has to be known wherever the
// import is bound. What the import binds expands at item position inside an
// `impl`, writing the block's methods, and its arms invoke two more exported
// macros of the same crate by bare name — the `local_inner_macros` chain that
// resolves in the crate that wrote the arms, not in this one.
//
// The glob form is written too, in its own module: `use speaker::*;` binds every
// macro the dependency exports, through the same rename.
// ---
extern crate speaker as voice;

use voice::forward_methods;

struct Pair(u32);

impl Pair {
    forward_methods! { left right }
}

mod globbed {
    use super::voice::*;

    pub struct Tagged(pub u32);

    impl Tagged {
        forward_methods! { only }
    }

    pub fn only_of(tagged: &Tagged) -> u32 {
        tagged.only()
    }
}

fn main() {
    let pair = Pair(20);
    println!("{} {}", pair.left(), pair.right());
    println!("{}", globbed::only_of(&globbed::Tagged(7)));
}
