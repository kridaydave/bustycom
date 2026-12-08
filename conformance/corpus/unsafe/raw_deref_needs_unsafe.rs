// kind = "error"
// code = "E0133"
// ---
// A raw-pointer read outside an `unsafe` block is rustc's E0133. The block is
// what admits it, so a compiler that reads through the pointer here would accept
// a program rustc refuses.
fn main() {
    let v: u8 = 1;
    let p: *const u8 = &v as *const u8;
    println!("{}", *p);
}
