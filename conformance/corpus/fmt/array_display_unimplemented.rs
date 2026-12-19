// kind = "error"
// code = "E0277"
//
// `Display` on an array is rustc's E0277 — `[i64; 3]` implements `Debug` and not
// `Display`, and no impl this build could write would change that. The refusal
// named the build instead ("this build formats integers, `bool`, string slices
// and types that implement `Display`"), which is a sentence about what the build
// cannot do where the truth is a sentence about the program: the array has no
// `Display` in rustc either.
// ---
fn main() {
    let a = [1i64, 2, 3];
    println!("{}", a);
}
