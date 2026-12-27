// kind = "pass"
// stdout = "true false true\n"
// exit = 0
//
// `Vec<u8>::ends_with`/`starts_with` reach the slice's byte-run test through the `Deref` target `[u8]`; syn's `bigint.rs` writes `self.digits.ends_with(&[0, 0])`.
// ---
fn main() {
    let v: Vec<u8> = vec![1, 0, 0];
    println!("{} {} {}", v.ends_with(&[0, 0]), v.ends_with(&[1]), v.starts_with(&[1, 0]));
}
