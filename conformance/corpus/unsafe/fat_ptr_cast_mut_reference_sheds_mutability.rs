// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
// A `&mut [u8]` where a `&[u8]` is wanted is a reference casting *down* in
// mutability, which rustc allows. The other direction — `&[u8] as &mut [u8]` —
// is the E0605 the case beside this one pins.
fn main() {
    let mut a: [u8; 2] = [1, 2];
    let r: &mut [u8] = &mut a;
    let s: &[u8] = r as &[u8];
    println!("{}", s.len());
}
