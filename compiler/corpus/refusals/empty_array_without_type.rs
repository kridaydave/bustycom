// An empty array literal with no type anywhere: nothing names its element, so there
// is no element to build. rustc refuses the program with `E0282`, and this build
// refuses it by name rather than picking an element nobody wrote.
fn main() {
    let empty = &[];
    println!("{}", empty.len());
}
