// kind = "error"
// code = "E0605"
// ---
// A raw fat pointer where a *reference* is wanted is E0605: `as` never makes a
// raw pointer a borrow, in any spelling. This build accepted it until the two
// spellings stopped sharing one `Ty` — the program then compiled and handed a
// caller write access no borrow had granted.
fn main() {
    let a: [u8; 2] = [1, 2];
    let p: *const [u8] = &a;
    let _s: &mut [u8] = p as &mut [u8];
}
