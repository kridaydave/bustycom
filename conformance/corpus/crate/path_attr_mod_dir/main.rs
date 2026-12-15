// kind = "pass"
// stdout = "66\n"
// exit = 0
//
// The `mod.rs` layout with a `#[path]`: `shapes/mod.rs` names `figures.rs` and the
// file is `shapes/figures.rs`. A `mod.rs` file's own directory is its declaring
// directory, so this hop has to stay one level deep — a loader that appended the
// module's name again (`shapes/shapes/`) or fell back to the crate root would not
// find it.
// ---
mod shapes;

fn main() {
    println!("{}", shapes::inner::area());
}
