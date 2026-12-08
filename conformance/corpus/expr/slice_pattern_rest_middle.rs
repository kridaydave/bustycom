// kind = "refuse"
// code = "BUSTY002"
// stdout = "1 3\n"
// exit = 0
//
// `[first, .., last]`: a rest with elements after it, whose index counts from the
// end of the slice. rustc accepts it and prints the first and last element; this
// build refuses the shape by name rather than reading `last` as a third element.
// ---
fn main() {
    let data = [1i64, 2, 3];
    let s: &[i64] = &data[..];
    match s {
        [first, .., last] => println!("{first} {last}"),
        _ => println!("other"),
    }
}
