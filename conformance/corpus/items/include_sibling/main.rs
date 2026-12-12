// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// An item-level `include!` splices a sibling file's items into the crate root, so
// `helper` is a root item and no `mod` declares it. Before the expander spliced
// the file, this was a call to a name nothing defined.
// ---
include!("sibling.rs");

fn main() {
    println!("{}", helper());
}
