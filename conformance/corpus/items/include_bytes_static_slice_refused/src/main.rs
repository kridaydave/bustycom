// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// A `static` whose initialiser is `include_bytes!` needs the bytes in read-only
// data with one address for the process; this build builds the array in the frame,
// so it refuses by name rather than publish a static that changes address. The
// refusal is the same shape a plain `b"a\0b"` initialiser meets, and the
// read-only-array unit is what retires both.
// ---
static BLOB: &[u8] = include_bytes!("../docs/blob.rs");

fn main() {
    println!("{}", BLOB.len());
}
