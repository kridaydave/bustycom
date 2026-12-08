// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// `*make()` reads through a value that names no storage: rustc materialises the
// temporary and reads the box's pointee. Refused by name — an `E0070` here would be
// rustc's code for a *write* to something that is not a place, and a build system
// reads an `E####` as an error rather than as busty declining the surface.
// ---
fn mkb() -> Box<i64> {
    Box::new(7)
}

fn main() {
    println!("{}", *mkb());
}
