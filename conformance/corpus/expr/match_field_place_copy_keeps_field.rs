// kind = "pass"
// stdout = "7 9 4 6 4 4 8 10\nSome(7) Some(9) Some(4) Some(5)\n"
// exit = 0
//
// A `match` whose scrutinee is a field projection reads the field and leaves it
// where it is whenever the pattern copies: rustc moves a payload out of a place
// only for a binding of a non-`Copy` value, and `Some(x)` over a `u64` copies.
// Every arm here prints the field **after** the match, because a case that only
// printed the matched value passes while the field is being emptied — `x` is
// right either way.
//
// The shapes are one per place rustc can name: the field's own place (`s.v`), a
// field of a field (`s.inner.v`), an element of an array field (`s.arr[0]`), a
// field of a tuple (`t.0.v`), the two control-flow spellings of the same question
// (`if let` and `while let`, whose second turn would read an emptied field), and a
// payload that is a `Copy` struct — a struct owns something by its shape, so the
// question is `Copy` and not ownership. Before the move-out was keyed on `Copy`,
// every one of these answered `None` on the field and `0` for the second read.
// ---
#[derive(Clone, Copy)]
struct P {
    a: u64,
}

struct Inner {
    v: Option<u64>,
}

struct S {
    v: Option<u64>,
    inner: Inner,
    arr: [Option<u64>; 2],
}

struct S2 {
    v: Option<P>,
}

fn main() {
    let s = S { v: Some(7), inner: Inner { v: Some(9) }, arr: [Some(4), Some(5)] };
    let c2 = S2 { v: Some(P { a: 4 }) };
    let a = match s.v { Some(x) => x, None => 0 };
    let b = match s.inner.v { Some(x) => x, None => 0 };
    let c = match s.arr[0] { Some(x) => x, None => 0 };
    let t = (Inner { v: Some(6) }, 1u64);
    let d = match t.0.v { Some(x) => x, None => 0 };
    let g = match c2.v { Some(q) => q.a, None => 0 };
    let h = match c2.v { Some(q) => q.a, None => 0 };
    let mut e = 0;
    if let Some(x) = s.v {
        e = x + 1;
    }
    let mut f = 0;
    let mut turns = 0;
    while let Some(x) = s.arr[1] {
        f += x;
        turns += 1;
        if turns == 2 {
            break;
        }
    }
    println!("{} {} {} {} {} {} {} {}", a, b, c, d, g, h, e, f);
    println!("{:?} {:?} {:?} {:?}", s.v, s.inner.v, s.arr[0], s.arr[1]);
}
