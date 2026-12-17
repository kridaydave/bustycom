// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
// The legal direction: a *reference* to a slice may become a raw pointer to the
// same element. It is the same two words, so nothing moves — `memchr`'s
// `slice as *const [u8]` and `NonNull::from(&v)` are written this way — and the
// length the borrow carried is the length the raw pair reads back.
fn main() {
    let a: [u8; 2] = [1, 2];
    let r: &[u8] = &a;
    let q: *const [u8] = r as *const [u8];
    let n = unsafe { (&*q).len() };
    println!("{}", n);
}
