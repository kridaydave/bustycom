// `String::into_bytes(self) -> Vec<u8>`: the string's three words are the three
// words a `Vec<u8>` is, so the vector is those words moved out where they sit and
// nothing is copied. `serde` (de/impls.rs) and `syn` (lit.rs) both call it. The
// length, a byte, a return position and a temporary receiver are each read, and the
// moved buffer still takes a `push`.
fn main() {
    let s = String::from("bytes here");
    let mut v: Vec<u8> = s.into_bytes();
    println!("{} {}", v.len(), v[0]);
    v.push(33);
    println!("{}", v.len());
    let from_temporary = String::from("temp").into_bytes();
    println!("{}", from_temporary.len());
    keeps_capacity();
}

fn keeps_capacity() {
    let mut s = String::with_capacity(32);
    s.push_str("ab");
    let v = s.into_bytes();
    println!("cap {} len {}", v.capacity(), v.len());
}
