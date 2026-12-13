// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// `zmij`'s own shape: the length is an `if` whose condition is an associated
// constant. rustc sizes `Table` at 0 bytes and runs the program, and this build
// folds the condition from the impl's own constant, so the same zero comes out.
// The row was written as a `BUSTY002` refusal while an associated constant folded
// only where the whole length was that path; the fold it waited for is what
// promoted it, with the value and exit unchanged.
// ---
struct Table {
    data: [u64; if Self::COMPRESS { 0 } else { 2 }],
}

impl Table {
    const COMPRESS: bool = true;
}

fn main() {
    println!("{}", std::mem::size_of::<Table>());
}
