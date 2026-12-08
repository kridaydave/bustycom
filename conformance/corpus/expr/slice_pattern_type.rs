// kind = "error"
// code = "E0529"
//
// A slice pattern against a value that is neither an array nor a slice: rustc's
// "expected an array or slice", which is a pattern error rather than a mismatch.
// ---
fn main() {
    let n = 3i64;
    match n {
        [a] => println!("{a}"),
        _ => println!("other"),
    }
}
