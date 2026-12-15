// kind = "pass"
// stdout = "got 3\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` first, over a vector payload, whose
// binding owns the buffer — the wrong arm leaves that buffer to the option's own scope,
// which is the double-free shape.
//
// `Vec<u8>` through a binding that moves the buffer out. The wrong branch would leave
// the option holding a payload an arm had already released, which is the shape that has
// aborted this build before; the case runs clean under valgrind on both arms.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This is the order that was wrong: `None` written first was read as a binding, so the
// first arm ran for both values, and only an `OptRef` scrutinee was affected.
// ---
fn main() {
    let a: Option<Vec<u8>> = Some(vec![1u8, 2, 3]);
    let b: Option<Vec<u8>> = None;
    match a {
        None => println!("a none"),
        Some(x) => println!("got {}", x.len()),
    }
    match b {
        None => println!("b none"),
        Some(x) => println!("got {}", x.len()),
    }
}
