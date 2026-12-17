// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
// `*const [u8] as *const [u8]`: the raw identity, which the two refusals beside
// this case must not have taken with them when the rename arm was narrowed.
fn main() {
    let a: [u8; 2] = [1, 2];
    let p: *const [u8] = &a;
    let q: *const [u8] = p as *const [u8];
    let n = unsafe { (&*q).len() };
    println!("{}", n);
}
