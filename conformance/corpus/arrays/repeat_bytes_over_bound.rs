// kind = "refuse"
// stdout = "0 0\n"
// exit = 0
// code = "BUSTY002"
//
// The first refused side of the repeat byte bound: 524289 two-byte elements is
// 1048578 bytes, two bytes past `MAX_REPEAT_BYTES`, while the *count* is well under
// `MAX_REPEAT_LEN` — so what refuses this is the bytes and nothing else. rustc builds
// and runs it, which is why the byte ceiling is a named refusal and not a silent
// frame: the backend frames an array at four times its bytes in an `i32`, and this
// bound is what keeps that arithmetic sound.
// ---
fn main() {
    let a = [0u16; 524289];
    println!("{} {}", a[0], a[524288]);
}
