// kind = "error"
// code = "E0277"
//
// A `Copy` bound asked of a tuple that holds a buffer: `(String, u8)` is `Copy`
// exactly when each member is, and `String` is not — so the call copying `t` twice
// is rustc's E0277 and never a copy of the tuple's header.
//
// The shape is `#804`'s counterexample, asked the other way round: that row pins the
// *second read* of the tuple (E0382) and this one pins the bound a generic call makes
// of it, which is answered in resolve by `Resolution::is_copy`'s tuple arm rather
// than by the checker. `(String, u8)` is the element pair that reads as copyable only
// if a tuple is judged by its first member or by its shape.
// ---
fn pair<T: Copy>(x: T) -> (T, T) {
    (x, x)
}

fn main() {
    let t = (String::from("x"), 1u8);
    let p = pair(t);
    let (a, b) = p;
    println!("{} {}", a.0, b.1);
}
