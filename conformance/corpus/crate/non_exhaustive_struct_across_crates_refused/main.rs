// kind = "error"
// code = "E0639"
//
// A type a dependency marked `#[non_exhaustive]` cannot be built with a struct
// expression from here: the declaration promises its shape may grow, so no literal
// this crate writes is the whole of it. rustc answers `E0639`.
//
// `#[non_exhaustive]` decides nothing inside the crate that wrote it, so the
// attribute is a fact only a *dependent* is held to — and the `struct` record had no
// field for it. The literal compiled here and the program ran.
// ---
fn main() {
    let c = helper::Config { width: 3 };
    println!("{}", c.width);
}
