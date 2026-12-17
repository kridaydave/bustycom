// kind = "pass"
// stdout = "2 9\n"
// exit = 0
//
// The `&mut` spelling of the same cast: the pair is written through, and the
// write lands in the array the borrow names.
// ---
fn main() {
    let mut named = [1u8, 2];
    let writable = &mut named as &mut [u8];
    writable[0] = 9;
    println!("{} {}", writable.len(), writable[0]);
}
