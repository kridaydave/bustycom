// kind = "error"
// code = "E0277"
// ---
// A slice reference reads its mutability from the same word as any other, so
// `&mut [u8]` is an exclusive borrow and no `Copy` — the length beside the address
// copies, the exclusive right to write through it does not.
trait Num: Copy {}

impl Num for &'static mut [u8] {}

fn main() {}
