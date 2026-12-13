// kind = "pass"
// stdout = "same text\n"
// exit = 0
//
// A fragment taken from the crate root's own directory: whatever directory the
// walk records, the includer's paths and the fragment's are the same place, so
// this must keep passing. It is the control that a fix does not simply stop
// recording anything.
// ---
include!("mods.rs");

static TEXT: &str = include_str!("expr.rs");

fn main() {
    println!("{}", TEXT.trim());
}
