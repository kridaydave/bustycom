// kind = "error"
// code = "E0382"
//
// A tuple holding an owning member is moved by a whole-value read, by the same
// rule an array is: `(String, u8)` owns a buffer, so the second use is a use of a
// moved value rather than a copy.
// ---
fn main() {
    let t = (String::from("x"), 1u8);
    let u = t;
    let v = t;
    println!("{} {}", u.0, v.1);
}
