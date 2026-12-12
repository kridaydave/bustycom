// kind = "error"
// code = "E0277"
//
// `[u8]` implements `Debug` and not `Display`, so `{}` on a `&[u8]` is rustc's
// E0277. This build printed the bytes as text instead, which accepted a program
// rustc rejects and made a slice look like the `&str` it is not.
// ---
fn main() {
    let v: Vec<u8> = vec![104u8, 105, 33];
    let b: &[u8] = &v[..];
    println!("{}", b);
}
