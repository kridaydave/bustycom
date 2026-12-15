// kind = "pass"
// stdout = "7\n7\n1 2\n4\n4\n"
// exit = 0
//
// A reference pattern `&p` matches a reference and applies `p` to the pointee,
// which is read out through the borrow. A `match` on a reference binds the value
// behind it, a `let`-pattern over one binds the same value, `&(a, b)` names a
// borrowed tuple's members, and `Some(&b)` over a `get(..)` answer binds the
// element — memchr's `Some(&first_byte)` at `arch/rabinkarp.rs:91`. The pointee
// is `Copy`, so the read copies and the borrow keeps its owner.
// ---
fn main() {
    let v = 7u8;
    let r: &u8 = &v;
    match r { &x => println!("{}", x), }
    let &y = r;
    println!("{}", y);
    let p = (1u8, 2u8);
    let q = &p;
    match q { &(a, b) => println!("{} {}", a, b), }
    let s: &[u8] = &[4, 5, 6];
    if let Some(&b) = s.first() { println!("{}", b); }
    match s.first() { Some(&z) => println!("{}", z), None => println!("none") }
}
