// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A generic item's const parameter is settled by the type the position expects:
// `let a: [u8; 3] = make();`, where `make` returns `[u8; N]`. Before the expected
// type was read for an open const length, this refused with `a generic argument is
// not determined by this call's arguments or its expected type`.
// ---
fn make<const N: usize>() -> [u8; N] {
    [7; N]
}

fn main() {
    let a: [u8; 3] = make();
    println!("{}", a.len());
}
