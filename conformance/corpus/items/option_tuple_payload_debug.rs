// kind = "pass"
// stdout = "Some((1, 2))\nSome(((4, 5), 6))\nSome((true, 3))\nSome((1, 2))\n[(1, 2), (3, 4)]\nSome((3, 4))\nSome((Small { x: 1, y: true }, 9))\nSome(3)\n"
// exit = 0
//
// TLDR: an `Option` whose payload is a tuple is a payload like any other,
// inferred members and nesting included.
//
// `Some((1, 2))` with no annotation was a hard `BUSTY001`: the payload was read
// off the value as an `Option` of the tuple's row, and that row's members were
// still integer inference variables — a shape MIR has no lowering for. The row
// is now settled (a free integer takes its fallback width, a free float its own,
// a nested tuple its members') before the option is built, so the payload the
// checker hands MIR is the one it would have settled the program to anyway.
//
// The third line infers a `bool` beside an integer, the fifth is a `Vec` of the
// same tuple shape (the element path settles the same way), and the seventh puts
// a struct beside an integer. A tuple holding a `String` is deliberately absent:
// the drop glue releases no member on this compiler today, so a plain binding of
// one leaks its buffer on master with no `Option` and no `{:?}` involved (TBE-440),
// and a case that printed one correctly would advertise a leaking shape. The case
// runs clean under valgrind for exactly that reason.
// ---
#[derive(Debug)]
struct Small {
    x: i32,
    y: bool,
}

fn main() {
    let o = Some((1, 2));
    println!("{:?}", o);
    println!("{:?}", Some(((4, 5), 6)));
    println!("{:?}", Some((true, 3)));
    println!("{:?}", Some((1u8, 2u8)));
    let v = vec![(1, 2), (3, 4)];
    println!("{:?}", v);
    println!("{:?}", v.get(1));
    println!("{:?}", Some((Small { x: 1, y: true }, 9)));
    println!("{:?}", Some(3));
}
