// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// An assignment is a deref-coercion site: `r` set from `b` writes a `&Box<u8>` into a
// `&u8` binding as the box's pointee reference. syn's `classify.rs` reassigns
// a `ty` from a `ret` that is a `&Box<Type>` from a match pattern.
// ---
fn f(b: &Box<u8>) -> u8 {
    let mut r: &u8 = b;
    r = b;
    *r
}

fn main() {
    let x = Box::new(3u8);
    println!("{}", f(&x));
}
