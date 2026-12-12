// kind = "error"
// code = "E0599"
//
// The byte-order read written as a method: rustc declares `from_le_bytes` as an
// associated function on the width and has no method of that name, so this is
// E0599. This build read it as a method of the value too, which compiled a program
// rustc rejects; the associated spelling remains the one it accepts.
// ---
fn main() {
    let v: i32 = 5;
    println!("{}", v.from_le_bytes([1, 2, 3, 4]));
}
