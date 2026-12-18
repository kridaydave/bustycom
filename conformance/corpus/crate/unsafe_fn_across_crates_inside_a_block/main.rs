// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The other half of the same fact: the call the dependent makes inside an
// `unsafe` block runs the dependency's body. A build that refused both halves
// would refuse the program rustc accepts, which is the failure direction the
// unsafety bit has to get right rather than the safe one.
// ---
fn main() {
    let value = unsafe { helper::poke() };
    println!("{value}");
}
