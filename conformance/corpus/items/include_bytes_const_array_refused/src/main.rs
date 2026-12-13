// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// The array-typed form of the case beside it: a `const` holding bytes needs
// storage that outlives every frame, and this build has no read-only array to
// name, so it refuses rather than hand out a pointer into a frame.
// ---
const BLOB: &[u8; 3] = include_bytes!("../docs/blob.rs");

fn main() {
    println!("{}", BLOB.len());
}
