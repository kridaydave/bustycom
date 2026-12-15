// kind = "pass"
// stdout = "1 2\nwhole 5 6\n"
// exit = 0
// ---
//
// A tuple behind a reference destructures the same way: `&(i32, i32)` is a
// `Ty::PrimRef` whose element is the tuple, so the pattern reads the two fields at
// the address the reference holds. rustc's default binding mode derefs, and so must
// the checker — this shape was `E0308 expected &{tuple}, found a tuple pattern`
// while the tuple was the one primitive pointee the checker did not name.
//
// A whole-tuple binding beside it is the control: a bare name over the reference
// binds the reference, so `tuple` here is a `&(i32, i32)` and its fields are read
// through that.
fn main() {
    let pair = (1i32, 2i32);
    let borrowed = &pair;
    match borrowed {
        (a, b) => println!("{} {}", a, b),
    }

    let whole = (5i32, 6i32);
    let reference = &whole;
    let bound: &(i32, i32) = match reference { tuple => tuple };
    println!("whole {} {}", bound.0, bound.1);
}
