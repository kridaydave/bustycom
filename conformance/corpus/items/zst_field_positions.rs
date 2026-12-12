// kind = "pass"
// stdout = "4 2\n4 2\n4 2\n4 4000000000\n1000 9\n0 1\n"
// exit = 0
//
// A run of zero-sized fields is a member of the layout with no bytes and no
// alignment of its own: two of them before a `u32` and two after it leave the
// struct at four bytes, alignment 2, whatever order they sit in, and a struct made
// only of them is zero bytes at alignment 1. The rule is the same in every
// position — first, last, middle, and a run at both ends — because the member is
// what a backend renders, and a member rendered as nothing at all (`void` in the
// IR text) is a module an assembler rejects rather than a wrong-number-to-read.
// The `u32` read back out of the four-way run is the value check: a layout that
// dropped or shifted the run reads a different number, and `4000000000` is not a
// value any of these fields' widths would hold by accident.
//
// Gated by a mutant of `82019a771` that renders a zero-sized member as `void`
// again (#313's shape): the LLVM arm rejects the module (`void type only allowed
// for function results`) and this case comes back as BUSTY001, which is the
// failure the `()` member is here to keep out. On the native arm the same
// mutant answers the sizes above, so the row discriminates on the arm the defect
// lived on rather than on the one that never had it.
// ---
struct First {
    a: (),
    b: u16,
    c: u8,
}

struct Last {
    a: u16,
    b: (),
    c: u8,
}

struct Middle {
    a: u16,
    b: (),
    c: (),
    d: u8,
}

struct Row {
    a: (),
    b: (),
    c: u32,
    d: (),
    e: (),
}

struct AllUnit {
    a: (),
    b: (),
}

fn main() {
    println!("{} {}", core::mem::size_of::<First>(), core::mem::align_of::<First>());
    println!("{} {}", core::mem::size_of::<Last>(), core::mem::align_of::<Last>());
    println!("{} {}", core::mem::size_of::<Middle>(), core::mem::align_of::<Middle>());
    let r = Row { a: (), b: (), c: 4000000000, d: (), e: () };
    println!("{} {}", core::mem::size_of::<Row>(), r.c);
    let f = First { a: (), b: 1000, c: 9 };
    println!("{} {}", f.b, f.c);
    println!("{} {}", core::mem::size_of::<AllUnit>(), core::mem::align_of::<AllUnit>());
}
