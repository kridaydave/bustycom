// kind = "pass"
// stdout = "4 4 287454020\n287454020\n287454020\n287454020\n"
// exit = 0
//
// A transparent struct's layout is its one non-trivial field's — and the *fields*
// still have to be readable, which is what this case is for. A `()` before the value
// contributes no byte, so sizes alone cannot tell a layout that kept it from one
// that dropped it; a field read can, because a projection indexes the layout by the
// declared position. Sizes and reads together are the whole promise.
// ---
#[repr(transparent)]
struct S {
    a: (),
    b: u32,
}

#[repr(transparent)]
struct T((), u32);

#[repr(transparent)]
struct U {
    a: (),
    b: u32,
    c: (),
}

#[repr(transparent)]
struct V {
    b: u32,
    a: (),
}

fn main() {
    let s = S { a: (), b: 0x11223344 };
    let t = T((), 287454020);
    let u = U { a: (), b: 287454020, c: () };
    let v = V { b: 287454020, a: () };
    println!("{} {} {}", core::mem::size_of::<S>(), core::mem::align_of::<S>(), s.b);
    println!("{}", t.1);
    println!("{}", u.b);
    println!("{}", v.b);
}
