// kind = "pass"
// stdout = "got 3\nb none\n"
// exit = 0
//
// TLDR: The same option matched twice, `None` second, over a vector payload, whose
// binding owns the buffer — the wrong arm leaves that buffer to the option's own scope,
// which is the double-free shape.
//
// `Vec<u8>` through a binding that moves the buffer out. The wrong branch would leave
// the option holding a payload an arm had already released, which is the shape that has
// aborted this build before; the case runs clean under valgrind on both arms.
//
// Both values are tried in one case, so the row proves the TAG decides and not the arm
// order: `a` is `Some` and `b` is `None`, and the two arms must answer differently.
// This order was already right, and it is here as the control — a corpus of
// `Some`-first cases alone stayed green while the defect was live, so every width
// carries both.
// ---
fn main() {
    let a: Option<Vec<u8>> = Some(vec![1u8, 2, 3]);
    let b: Option<Vec<u8>> = None;
    match a {
        Some(x) => println!("got {}", x.len()),
        None => println!("a none"),
    }
    match b {
        Some(x) => println!("got {}", x.len()),
        None => println!("b none"),
    }
}
