// kind = "pass"
// stdout = "41 42\n"
// exit = 0
// ---
// A write through `*mut T` lands in the referent, and the plain read of it sees
// the write: the pointer carries the place's own address, not a copy.
fn main() {
    let mut v: u8 = 41;
    let p: *mut u8 = &mut v as *mut u8;
    unsafe {
        *p = 42;
    }
    println!("{} {}", 41, v);
}
