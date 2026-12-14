// kind = "pass"
// stdout = "5\n9\n"
// exit = 0
//
// A borrow of a box: `&b` and `&mut b` where `b` is a `Box<T>`. The reference is one
// word over the address the box holds, which is the `RefTo` row a written `&Box<[T]>`
// and `&String` already resolve to — a box was not one of them, so a `let` that
// borrows one was refused by name ("a reference to `Box<i64>`") on a program rustc
// runs.
//
// The write is the half that would lie if the row were wrong: a store through `**w`
// lands in the allocation the box owns, and the read after it is the box's own value,
// not the reference's. Two pointee widths (`i64` and `u8`) so a reference that carried the
// wrong width would print a value neither side of the program wrote.
// ---
fn main() {
    let b = Box::new(5i64);
    let r = &b;
    println!("{}", **r);
    let mut m = Box::new(1u8);
    let w = &mut m;
    **w = 9;
    println!("{}", *m);
}
