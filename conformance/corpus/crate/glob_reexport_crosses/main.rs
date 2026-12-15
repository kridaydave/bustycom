// kind = "pass"
// stdout = "7\n21\n"
// exit = 0
//
// `helper` flattens its whole API out of a private module with `pub use
// shapes::*`, which is how a crate publishes a surface without writing a path
// per item. The image has no glob in it, so each name the glob bound is a
// re-export of its own: `seven` (a free function), `Mixer` (a type) and
// `Mixer::blended` (an inherent method taking the type by reference) all cross.
//
// Before the glob was read as a set the image carried `crate helper` and nothing
// else — no record, no `withheld` line — and this program was `E0425 cannot find
// value seven`, which is what a dependent of a flattened crate met.
// ---
use helper::Mixer;

fn main() {
    println!("{}", helper::seven());
    let mixer = Mixer { base: 7 };
    println!("{}", mixer.blended(7));
}
