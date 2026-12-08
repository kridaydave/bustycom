// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A `Box` is one heap address holding a value: `Box::new` allocates it, `*b`
// reads it back, and `&*b` takes the address of what the box owns.
// ---
fn main() {
    let b = Box::new(7i64);
    let r = &*b;
    println!("{}", *r);
}
