// kind = "pass"
// stdout = "120\n300\nnone\n"
// exit = 0
//
// `Some(&b)` over the `Option<&T>` that `first` and `get` answer: the reference
// pattern matches what the reference names, so `b` is the byte rather than the
// pointer, and `u8`/`u16` differ only in the pointee's width. `memchr` writes this
// shape three times (`rabinkarp.rs:91,199`, `shiftor.rs:42`) and it was the wall
// behind its `count` receiver.
// ---
fn main() {
    let hay: &[u8] = b"xyz";
    match hay.first() {
        Some(&b) => println!("{}", b),
        None => println!("none"),
    }
    let wide: &[u16] = &[7u16, 300];
    match wide.get(1) {
        Some(&v) => println!("{}", v),
        None => println!("none"),
    }
    match wide.get(9) {
        Some(&v) => println!("{}", v),
        None => println!("none"),
    }
}
