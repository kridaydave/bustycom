// kind = "error"
// code = "E0277"
// ---
// `Option<&mut u8>` is the exclusive borrow it holds beside a tag, so it takes the
// borrow's answer rather than the tag's: `Option<T>` is `Copy` exactly when `T` is,
// and rustc refuses the impl that promises otherwise. `Option<&u8>` beside it is
// `Copy` and is the spelling this build must keep accepting.
trait Num: Copy {}

impl Num for Option<&'static mut u8> {}

fn main() {}
