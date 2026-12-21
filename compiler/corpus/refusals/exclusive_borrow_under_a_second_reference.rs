// The loan a `&mut` takes is a loan of the place even when the reference it sits in
// is borrowed again: `&&mut m` is `&(&mut m)`, and rustc's borrow checker reaches the
// inner loan through the reference value. Held by `d` and read after the second
// borrow, it is E0499 at that second `&mut m`. Without it this build ran a program
// rustc refuses, one write away from two live exclusive references to one place.
fn main() {
    let mut m = 1u8;
    let d = &&mut m;
    let e = &mut m;
    *e = 7;
    println!("{}", d);
}
