// kind = "error"
// code = "E0606"
// ---
// A shared reference where a mutable raw pointer is wanted is E0606 rather than
// E0605: the borrow is an address, so this is a pointer cast refused for the
// write access it would hand out. `&mut [u8] as *const [u8]` is legal and
// `&[u8] as *mut [u8]` is not, which is the mutability half of the rule the two
// E0605 cases pin.
fn main() {
    let a: [u8; 2] = [1, 2];
    let r: &[u8] = &a;
    let _p: *mut [u8] = r as *mut [u8];
}
