// kind = "pass"
// stdout = "root text\n"
// exit = 0
//
// An item `include!` splices a subdirectory's file, and the crate root's own
// `include_str!` still names the file beside it. The spliced items keep the
// invocation's span and `FileId`, so the fragment's directory was recorded
// against the *includer's* id and every later relative path in the crate root
// resolved beside the fragment: this printed `sub text` with no diagnostic.
// `root text` is what rustc prints.
// ---
include!("sub/mods.rs");

static TEXT: &str = include_str!("expr.rs");

fn main() {
    println!("{}", TEXT.trim());
}
