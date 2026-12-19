// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// The `unsafe impl` rustc asks for when the declaration says `unsafe trait`, which
// this build refused with `E0199` — a false refusal, and the direction that breaks
// every crate shaped like bytemuck: the only way to implement its `Pod` is the
// spelling that was answered "implementing the trait `Blob` is not unsafe".
//
// The sibling `unsafe_trait_impl_needs_unsafe.rs` is the omission, and it must keep
// refusing `E0200`.
// ---
unsafe trait Blob {
    fn bytes(&self) -> i64;
}

struct S;

unsafe impl Blob for S {
    fn bytes(&self) -> i64 {
        1
    }
}

fn main() {
    println!("{}", Blob::bytes(&S));
}
