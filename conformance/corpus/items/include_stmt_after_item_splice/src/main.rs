// kind = "pass"
// stdout = "root show\n"
// exit = 0
//
// The same leak in statement position, with the splice written after the call it
// misdirects: the body's `include!("show.rs")` names the file beside this one.
// ---
fn main() {
    include!("show.rs");
}

include!("sub/mods.rs");
