// kind = "pass"
// stdout = "2 false 2 2 2 2 2\n"
// exit = 0
//
// `len` and `is_empty` asked through a written reference to a counted handle:
// `h.len()` on an `h: &Rc<Vec<T>>`. rustc's probe walks the reference to the
// handle and reads the handle's word; this build asked the pointee's type and
// then read the *reference* as if it were the handle, so the handle's own
// memory was read through a vector's layout and the call printed `0` — a
// program that compiled, printed a number and exited 0. `(*h).len()` answered
// correctly all along, which is the shape the written reference reduces to.
//
// Every line past the first pins a push of the same mechanism: an `Arc`, a
// `String` payload, a box around the handle, and a second reference level. The
// fifth line re-reads the handle after a reference read of it and pins the
// other half of the repair — a read through the reference must not run the
// handle's drop glue, which a value-shaped step did (the next `rc.len()`
// printed 0 with the vector freed).
// ---
use std::rc::Rc;
use std::sync::Arc;

fn main() {
    let rc = Rc::new(vec![1u8, 2]);
    let h = &rc;
    print!("{} ", h.len());
    print!("{} ", h.is_empty());
    let hh = &h;
    print!("{} ", hh.len());

    let arc = Arc::new(vec![1u8, 2]);
    let ah = &arc;
    print!("{} ", ah.len());

    let text = Rc::new(String::from("ab"));
    let th = &text;
    print!("{} ", th.len());

    let boxed = Box::new(Rc::new(vec![1u8, 2]));
    print!("{} ", boxed.len());

    println!("{}", rc.len());
}
