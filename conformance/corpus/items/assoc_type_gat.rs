// kind = "refuse"
// code = "BUSTY002"
// stdout = "x\n"
// exit = 0
//
// A generic associated type: a shape this build does not read, refused by name
// rather than dropped.
// ---
trait Sealed {
    type Buffer<T>;
}

fn main() {
    println!("x");
}
