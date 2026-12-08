// kind = "pass"
// stdout = "1\n9\n"
// exit = 0
//
// A `Box` is one heap address holding a value: `Box::new` allocates it, `*b`
// reads it back, and assigning through `*b` puts a new value in its place.
// ---
fn main() {
    let mut b = Box::new(1i64);
    println!("{}", *b);
    *b = 9;
    println!("{}", *b);
}
