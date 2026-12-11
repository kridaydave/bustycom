// `#[path = "..."]` on a `mod` reads the named file relative to the file
// that declares the module, not the `name.rs` beside it: proc-macro2's
// `#[path = "wrapper.rs"] mod imp;` is the shape. The file this reads is
// `renamed.rs` beside this root, whose name no module search would find.
#[path = "renamed.rs"]
mod imp;

fn main() {
    println!("{}", imp::answer());
}
