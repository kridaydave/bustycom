// kind = "pass"
// stdout = "9\n1 5\n"
// exit = 0
//
// A borrow of a place leaves that place's width open, exactly as rustc does: the
// unsuffixed `0` handed to `&mut T` is still an open integer at the borrow, and
// the statement after it is what settles the width to `u8`. Taking rustc's
// fallback at the borrow instead decided `i32` there and refused the assignment.
// memchr's `arch/all/packedpair/mod.rs:185` is this shape: a tuple destructuring
// binds two unsuffixed literals, and a later `u8::try_from(i).unwrap()` settles
// them. `core::mem::swap` is the same rule through the prelude's own generic.
// ---
fn fill<T>(x: &mut T, v: T) {
    *x = v;
}

fn main() {
    let mut a = 0;
    fill(&mut a, 7u8);
    a = 9u8;
    println!("{}", a);

    let mut b = 0;
    let mut c = 1;
    core::mem::swap(&mut b, &mut c);
    c = 5u8;
    println!("{} {}", b, c);
}
