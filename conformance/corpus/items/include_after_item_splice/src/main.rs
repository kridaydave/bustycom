// kind = "pass"
// stdout = "root expr\n"
// exit = 0
//
// An item `include!` splices a subdirectory's file into this one, and the body's
// own `include!("expr.rs")` still names a file beside *this* file. The spliced
// items keep the invocation's span and `FileId`, so the fragment's directory was
// being recorded against the includer's file id: this printed `spliced expr`
// with no diagnostic. `root expr` is what rustc prints.
// ---
include!("sub/mods.rs");

fn main() {
    println!("{}", include!("expr.rs").trim());
}
