// kind = "pass"
// stdout = "21\n"
// exit = 0
//
// A `#[path]` on a module in the crate root reads the file it names, beside the root,
// instead of the `shapes.rs` the by-name search would look for. The case ships no
// `shapes.rs` at all, so a loader that ignored the attribute cannot even find a file
// to compile: it stops with `E0583` instead of printing the named file's line.
// ---
#[path = "shapes_impl.rs"]
mod shapes;

fn main() {
    println!("{}", shapes::area());
}
