// kind = "error"
// code = "E0277"
//
// The same obligation one layer out: `impl Eq for X` written by hand with no
// `PartialEq` impl is the same program as the row above and rustc refuses it the
// same way. It was a leniency here before the shipped comparison traits declared
// what they promise each other — the derive's guard covered the derived spelling
// and nothing covered the written one.
// ---
struct X {
    v: u8,
}

impl Eq for X {}

fn main() {
    let x = X { v: 1 };
    let _ = x;
}
