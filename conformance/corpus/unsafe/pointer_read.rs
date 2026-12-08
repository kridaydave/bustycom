// kind = "pass"
// stdout = "12 13\n"
// exit = 0
// ---
// A raw pointer taken from a reference, read back through an `unsafe` block. The
// address is the reference's own, so the value read is the value written.
fn main() {
    let v: u8 = 12;
    let p: *const u8 = &v as *const u8;
    let read = unsafe { *p };
    println!("{} {}", read, v + 1);
}
