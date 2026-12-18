// kind = "error"
// code = "E0109"
//
// The same turbofish on the *left* side of a write: `f::<u8> = 4;`. An assignment
// target is read through the place walk's write door, which took the binding by
// name and dropped the written arguments on the floor — the program compiled and
// printed `4`, where rustc refuses it with E0109. The parser keeps the arguments
// on the place for this door to ask about.
// ---
fn main() {
    let mut f = 3;
    f::<u8> = 4;
    println!("{}", f);
}
