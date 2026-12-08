// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// A reference as the binding of a `'static` associated type: refused by name. A
// binding that holds a borrow cannot keep the promise the declaration wrote, and
// this build says so rather than accepting it unchecked.
// ---
trait Sealed {
    type Buffer: 'static;
}

struct A {
    v: u32,
}

impl Sealed for A {
    type Buffer = &'static i64;
}

fn main() {
    println!("x");
}
