// kind = "error"
// code = "E0210"
//
// The first local type in the sequence is the trait's argument `LocalStruct`, but
// the impl writes its own parameter `T` before it and a bare parameter covers
// nothing: rustc's E0210 — "type parameter `T` must be covered by another type
// when it appears before the first local type".
// ---
struct LocalStruct;

impl<T> AsRef<LocalStruct> for T {
    fn as_ref(&self) -> &LocalStruct {
        panic!("unreachable")
    }
}

fn main() {
    println!("{}", 1);
}
