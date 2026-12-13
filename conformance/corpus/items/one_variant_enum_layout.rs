// kind = "pass"
// stdout = "0 1\n2 1\n0 1\n2 2\n8 4\n7 9\n4242\n"
// exit = 0
//
// A one-variant enum is a zero-sized type, and a zero-sized type is a member with
// no bytes: rustc gives `enum One { A }` no discriminant to store (0/1) and
// `enum Carry { A(u16) }` its payload's width (2/2). The rows that matter are the
// aggregates, because that is where a tag nobody can read still costs layout: an
// `Outer` of `u8`, `One`, `u8` is 2 bytes at alignment 1, and a build that wrote a
// machine-word tag for the single-variant enum answered 12 at alignment 4 — wrong
// `size_of`, wrong `align_of`, and the wrong offset for the field after it.
//
// `7 9` is that last one read back: a layout that moved `b` one slot keeps both
// numbers only because both are read through the same wrong offset, so the sizes
// above are the assertion and this line is the value check. The match on `Carry`
// is the other half of the same rule — a shape with one variant has nothing to tell
// apart, so there is no tag for the pattern to test and none for the payload to sit
// behind.
// ---
use core::mem::{align_of, size_of};

enum One {
    A,
}

enum Carry {
    A(u16),
}

struct Outer {
    a: u8,
    e: One,
    b: u8,
}

struct Sole {
    e: One,
}

fn label(c: Carry) -> u16 {
    match c {
        Carry::A(v) => v,
    }
}

fn main() {
    println!("{} {}", size_of::<One>(), align_of::<One>());
    println!("{} {}", size_of::<Outer>(), align_of::<Outer>());
    println!("{} {}", size_of::<Sole>(), align_of::<Sole>());
    println!("{} {}", size_of::<Carry>(), align_of::<Carry>());
    println!("{} {}", size_of::<(One, u8, One, u32)>(), align_of::<(One, u8, One, u32)>());
    let o = Outer { a: 7, e: One::A, b: 9 };
    println!("{} {}", o.a, o.b);
    println!("{}", label(Carry::A(4242)));
}
