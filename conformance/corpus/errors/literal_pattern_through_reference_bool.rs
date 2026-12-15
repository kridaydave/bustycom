// kind = "error"
// code = "E0308"
// ---
//
// The same guard one type over: `&true` names a `bool`, and an integer literal
// pattern against it is rustc's `E0308 expected bool, found integer`. A `bool` has
// exactly two values and neither is a number, so no arm of integer patterns can
// ever be reached.
fn main() {
    let flag = true;
    let borrowed = &flag;
    match borrowed {
        0 => println!("zero"),
        _ => println!("other"),
    }
}
