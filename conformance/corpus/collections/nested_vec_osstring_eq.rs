// kind = "pass"
// stdout = "true false\n"
// exit = 0
// ---
//
// Equality of a `Vec<Vec<OsString>>` compares the inner text vectors element by
// element; clap_builder's `MatchedArg` derives `PartialEq` with a `raw_vals`
// field of this shape.
fn main() {
    let a: Vec<Vec<std::ffi::OsString>> = vec![vec![std::ffi::OsString::from("x")]];
    let b: Vec<Vec<std::ffi::OsString>> = vec![vec![std::ffi::OsString::from("x")]];
    let c: Vec<Vec<std::ffi::OsString>> = vec![vec![std::ffi::OsString::from("y")]];
    println!("{} {}", a == b, a == c);
}
