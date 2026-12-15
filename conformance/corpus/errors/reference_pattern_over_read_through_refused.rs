// kind = "refuse"
// stdout = "3 4\n"
// exit = 0
// code = "BUSTY002"
// ---
//
// `&P { .. }` over a `&P`: the scrutinee is a reference this build already reads
// through, so the written `&` names the reference the binding mode consumed. rustc
// runs the program, because a `Copy` struct's fields can be read out of the borrow.
// This build refuses it by name rather than binding fields out of a place the
// reference still owns — the widening is a unit of its own.
struct P {
    a: u8,
    b: u16,
}

fn main() {
    let p = P { a: 3, b: 4 };
    let r = &p;
    match r {
        &P { a, b } => println!("{} {}", a, b),
    }
}
