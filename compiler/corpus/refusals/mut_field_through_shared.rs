// A `&mut` subslice of an array behind a shared reference, through a field of a
// generic wrapper.
struct Wrap<T> {
    v: T,
}

fn main() {
    let a = [1, 2, 3];
    let w = Wrap { v: &a };
    let m = &mut w.v[..];
    println!("{}", m[0]);
}
