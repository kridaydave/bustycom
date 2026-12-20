// kind = "error"
// code = "E0499"
//
// Two exclusive borrows of one place, one statement apart. rustc's region for the
// first runs to the last read of `d`, and `d` is printed after the second borrow, so
// the second `&mut m` is a second mutable borrow at a time the first is still live —
// E0499, naming `m`. The pair is legal once nothing reads `d` again, which is what
// `sequential_exclusive_borrows_of_one_place.rs` pins.
// ---
fn main() {
    let mut m = 1u8;
    let d = &mut m;
    let e = &mut m;
    *e = 7;
    println!("{}", d);
}
