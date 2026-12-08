// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// A written `Box<Marker>` of a zero-sized type is refused wherever it is written,
// including in a `let` annotation: there is no storage to allocate.
// ---
struct Marker;

fn main() {
    let b: Box<Marker> = Box::new(Marker);
    println!("x");
}
