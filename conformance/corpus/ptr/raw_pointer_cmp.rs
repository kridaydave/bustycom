// kind = "pass"
// stdout = "Less\n"
// exit = 0
//
// `*const T::cmp` orders two addresses; syn compares two `*const Entry` cursors.
// ---
fn main() {
    let v = [1u8, 2u8];
    let a = v.as_ptr();
    let b = unsafe { a.add(1) };
    println!("{:?}", a.cmp(&b));
}
