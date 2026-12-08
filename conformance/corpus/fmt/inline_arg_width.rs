// kind = "refuse"
// code = "BUSTY002"
// stdout = "   42\n"
// exit = 0
//
// An inline format argument with a width spec. rustc pads the value; this build's
// formatter has no fill, alignment or width, and says so by name instead of
// printing the number unpadded.
// ---
fn main() {
    let n = 42i64;
    println!("{n:>5}");
}
