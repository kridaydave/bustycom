// A write into an array behind a shared reference, reached through a field of a
// generic wrapper: the field's own type decides writability, and it is a `&[T]`.
struct Wrap<T> {
    v: T,
}

fn main() {
    let a = [1, 2, 3];
    let mut w = Wrap { v: &a };
    w.v[0] = 9;
    println!("{}", w.v[0]);
}
