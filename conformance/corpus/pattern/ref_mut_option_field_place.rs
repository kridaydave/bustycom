// kind = "pass"
// stdout = "Some(7)\n"
// exit = 0
//
// TLDR: a `ref mut` into an `Option` held in a field writes the field: `Some(ref
// mut v)` borrows the payload of `w.o`, so `*v += 3` leaves `Some(7)`.
//
// The tag this pattern tests is the tag of the `Option` at the field, and the
// payload it binds is the field's payload: both are read at the place the
// pattern names, which is what makes the write reach `w.o` rather than a copy of
// the struct around it.
// ---
struct W {
    o: Option<i32>,
}

fn main() {
    let mut w = W { o: Some(4) };
    match w {
        W { o: Some(ref mut v) } => *v += 3,
        W { o: None } => {}
    }
    println!("{:?}", w.o);
}
