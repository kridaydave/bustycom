// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// `[T; N]` is an `IntoIterator` by value, and an array of a `Copy` element walks
// as the sequence of values it holds. rustc's loop binds each element; this one
// does too, and the array is untouched after the loop.
// ---
fn main() {
    let a = [1u32, 2, 3];
    let mut total = 0;
    for x in a {
        total += x;
    }
    println!("{}", total);
}
