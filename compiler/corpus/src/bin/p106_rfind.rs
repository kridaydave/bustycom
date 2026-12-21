// `str::rfind` / `String::rfind`: `find` from the end, answering the byte index of
// the last occurrence (`Option<usize>`). `serde_json`'s `error.rs:511`
// `msg.rfind(" at line ")` and `syn`'s `lit.rs` call it. The byte index (not scalar)
// is proven by a multi-byte character before the match; the empty pattern at the
// length and the absent pattern as `None` are rustc's two edges.
fn main() {
    let s = String::from("aXbXc");
    match s.rfind('X') { Some(i) => println!("{}", i), None => println!("none") }
    let m = "héllo wörld";
    match m.rfind('o') { Some(i) => println!("{}", i), None => println!("none") }
    let e = "abc";
    match e.rfind("") { Some(i) => println!("{}", i), None => println!("none") }
}
