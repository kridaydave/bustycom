// `Option<T>` whose payload is the enclosing item's own type parameter: the tag
// and the payload keep the parameter in the element slot, and the instantiation
// supplies the argument. rustc prints `3` here; this build refused the payload
// until the option carried a bare parameter, which is the shape an owning
// iterator's `next` answers (`alloc::vec::IntoIter<T>::next -> Option<T>`).
fn wrap<T: Copy>(value: T) -> Option<T> {
    Some(value)
}

fn main() {
    println!("{}", wrap(3u8).unwrap());
}
