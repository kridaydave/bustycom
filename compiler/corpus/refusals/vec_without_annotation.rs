// A vector made by `Vec::new` with no annotation: nothing names its element, and
// rustc's E0282 is the error. A compiler that picked `i32` for it would compile a
// program rustc refuses.
fn main() {
    let v = Vec::new();
    println!("{}", v.len());
}
