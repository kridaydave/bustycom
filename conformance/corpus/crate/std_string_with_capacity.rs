// kind = "pass"
// stdout = "4 0\nhi 4 2\n0\n"
// exit = 0
//
// `String::with_capacity(n)` promises the room and nothing live, and `capacity()`
// is the third word that promise is written in. The row prints it before and after
// a push, so an empty `String` that ignored its capacity (the shape `String::new`
// has) prints `0` on the first line and fails here — the number is read, not
// assumed. `String::with_capacity(0)` allocates no bytes and reports `0`.
// ---
fn main() {
    let mut s = String::with_capacity(4);
    println!("{} {}", s.capacity(), s.len());
    s.push_str("hi");
    println!("{} {} {}", s, s.capacity(), s.len());
    let empty = String::with_capacity(0);
    println!("{}", empty.capacity());
}
