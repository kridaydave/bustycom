// kind = "pass"
// stdout = "4\n5 2\n4\n"
// exit = 0
//
// A mutable borrow of a literal, an array literal and a struct literal bound by a
// `let`: each takes a slot the way its immutable spelling always has, and the slot
// is a place the program writes through — a starred write, an indexed write and a
// field write. The mutable spellings in an *argument* position already worked,
// which is what says the slot itself is writable and the mutability was never the
// thing the widening was gated on; the slot holds nothing that needs a drop either
// way, so it is registered only when it owns something and this shape's release is
// a no-op.
// ---
struct S {
    a: u32,
}

fn main() {
    let r = &mut 3u32;
    *r = 4;
    println!("{}", *r);
    let a = &mut [1u32, 2];
    a[0] = 5;
    println!("{} {}", a[0], a[1]);
    let s = &mut S { a: 1 };
    s.a = 4;
    println!("{}", s.a);
}
