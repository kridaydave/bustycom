// `impl Copy for [u8]`: a slice has no size, so it has no values to copy and
// rustc refuses the impl with E0206 ("the trait `Copy` cannot be implemented for
// this type"). It also gives E0117 — the trait is foreign and so is the type —
// but this build does not model coherence, so the size is the reason it can give.
//
// A bare `[T]` is the one unsized spelling `Ty` cannot keep: it reads as
// `Ty::Slice`, which is the pair `&[T]` is, and the pair *is* `Copy`. The written
// type is the only record that the `&` was left off.
impl Copy for [u8] {}

fn main() {}
