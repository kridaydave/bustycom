// kind = "refuse"
// code = "BUSTY002"
// stdout = "1 2\n"
// exit = 0
//
// `rest @ ..`: a rest bound to a name, which is a subslice value this build has no
// way to hand out. rustc binds it and prints all three elements; the shape is
// refused by name rather than read as a plain `..`.
// ---
fn main() {
    let data = [1i64, 2, 3];
    let s: &[i64] = &data[..];
    match s {
        [first, rest @ ..] => println!("{first} {}", rest.len()),
        _ => println!("none"),
    }
}
