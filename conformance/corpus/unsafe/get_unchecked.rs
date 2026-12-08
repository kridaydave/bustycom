// kind = "pass"
// stdout = "30 10\n"
// exit = 0
// ---
// `get_unchecked` inside the `unsafe` block that admits it: the element's own
// address, read back, at an index the caller promised is in bounds.
fn main() {
    let a = [10u8, 20, 30];
    let s: &[u8] = &a;
    let last = unsafe { *s.get_unchecked(2) };
    let first = unsafe { *s.get_unchecked(0) };
    println!("{} {}", last, first);
}
