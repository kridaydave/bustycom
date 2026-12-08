// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// `Box::new` of a zero-sized struct: there is no storage to allocate, so the
// surface is refused by name rather than given an allocation of no bytes.
// ---
struct Marker;

fn main() {
    let b = Box::new(Marker);
    println!("x");
}
