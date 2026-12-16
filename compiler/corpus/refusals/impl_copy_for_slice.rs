// `impl Copy for [u8]`: a slice has no size, so it has no values to copy and
// rustc refuses the impl with E0206 ("the trait `Copy` cannot be implemented for
// this type"), and with E0117 first — the trait is foreign and so is the type.
// This build models both rules and emits E0206 alone: coherence stands aside for an
// unsized `Copy` subject so a reader meets the sharper sentence, and this table
// asserts exactly one diagnostic per case, which is what keeps a cascade from
// reading as coverage. `conformance/corpus/errors/impl_copy_for_unsized_slice.rs`
// records rustc's whole answer (`["E0117", "E0206"]`) and holds it there.
//
// A bare `[T]` is the one unsized spelling `Ty` cannot keep: it reads as
// `Ty::Slice`, which is the pair `&[T]` is, and the pair *is* `Copy`. The written
// type is the only record that the `&` was left off.
impl Copy for [u8] {}

fn main() {}
