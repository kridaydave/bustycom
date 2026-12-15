// kind = "pass"
// stdout = "1 3\n"
// exit = 0
//
// `[first, .., last]`: a rest with elements after it, whose index counts from the
// end of the slice. rustc accepts it and prints the first and last element; this
// build used to refuse the shape by name, and now reads `last` from the length
// less one rather than as a third element — the arithmetic a `&s[a..b]` subslice
// does, with the end counted back from the length.
// ---
fn main() {
    let data = [1i64, 2, 3];
    let s: &[i64] = &data[..];
    match s {
        [first, .., last] => println!("{first} {last}"),
        _ => println!("other"),
    }
}
