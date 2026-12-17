// kind = "error"
// code = "E0109"
//
// The same turbofish in a formatting argument. A format argument borrows the
// binding it names without passing through the value arm, which is the third door;
// before the guard this printed `3` where rustc refuses the program.
// ---
fn main() {
    let f = 3;
    println!("{}", f::<u8>);
}
