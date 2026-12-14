// kind = "error"
// code = "E0308"
//
// The direction that is never implicit: a `&u32` cannot fill a `&mut u32`
// position. The accepting fix for the shared reborrow must not make this one
// pass — a value behind a shared borrow has no promise that its place is
// writable, so rustc's `E0308` is the answer and it stays `E0308` here.
// ---
fn main() {
    let v = 3u32;
    let s = &v;
    let m: &mut u32 = s;
    println!("{}", *m);
}
