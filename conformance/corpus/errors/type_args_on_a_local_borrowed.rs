// kind = "error"
// code = "E0109"
//
// The same turbofish, read as a *place* rather than a value: `&f::<u8>`. A borrow
// takes its operand through the place walk, which is the second door the guard has
// to ask at — the value arm alone left this spelling accepting the binding and
// printing `3`.
// ---
fn main() {
    let f = 3;
    let g = &f::<u8>;
    println!("{}", *g);
}
