// kind = "pass"
// stdout = "33\n"
// exit = 0
//
// A `#[path]` inside a module file that is not the crate root: `shapes.rs` carries a
// `#[path]` naming `figures.rs`, and rustc reads that path relative to the directory
// of the file carrying the attribute — `figures.rs` beside `shapes.rs`. Reading it
// from the module's own directory (`shapes/figures.rs`, where its by-name children
// would go) is a different question and finds nothing, so a loader that conflated the
// two would fail to find the crate's own source.
// ---
mod shapes;

fn main() {
    println!("{}", shapes::inner::area());
}
