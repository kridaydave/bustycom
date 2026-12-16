// `u8` is a primitive and `T` is an uncovered parameter, so nothing in the sequence
// is local: rustc's E0210, the sentence for a parameter no local type can take.
impl<T> AsRef<T> for u8 {
    fn as_ref(&self) -> &T {
        panic!("unreachable")
    }
}

fn main() {
    println!("{}", 1);
}
