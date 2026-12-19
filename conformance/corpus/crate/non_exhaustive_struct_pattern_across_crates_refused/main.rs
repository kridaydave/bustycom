// kind = "error"
// code = "E0638"
//
// A struct **pattern** against a type a dependency marked `#[non_exhaustive]` needs
// a `..`: the declaration may grow a field this crate cannot name, so naming every
// field the image carries is not naming the whole value. rustc answers `E0638`.
//
// This is the same property as the struct *literal* case (`E0639`) on its other
// surface — building the value and destructuring it are the two things
// `#[non_exhaustive]` takes away — and it is out of reach of the literal's check,
// which only asks where a literal is written.
// ---
fn main() {
    let c = helper::Config::new();
    let helper::Config { width } = c;
    println!("{}", width);
}
