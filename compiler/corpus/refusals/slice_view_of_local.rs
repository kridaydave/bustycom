// A slice return is accepted only when a `&` parameter or the receiver supplies the
// borrow, so the body's own tail has to prove it: `&local[..]` is a view into a frame
// that is gone by the time the caller reads it, which is rustc's E0515, and this build
// refuses it at the tail by name rather than handing back an address into a dead frame.
// The two words a slice is — an address and a length — make that the easiest dangling
// pointer to introduce, which is why the shape is pinned here.
fn view(x: &[u8]) -> &[u8] {
    let local = [1u8, 2u8];
    &local[..]
}

fn main() {
    let data = [0u8];
    println!("{:?}", view(&data));
}
