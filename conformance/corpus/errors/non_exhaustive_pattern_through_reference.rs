// kind = "error"
// code = "E0004"
// ---
//
// A literal pattern over a reference still names one value of the pointee: `&i32`
// has 2^32 of them and `5` is one, so a `match` with no `_` arm is non-exhaustive —
// rustc's `E0004`, the same answer the pattern gives against a plain `i32`. The
// reference is read through, not matched away.
fn main() {
    let n = 5i32;
    let borrowed = &n;
    match borrowed {
        5 => println!("five"),
    }
}
