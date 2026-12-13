// A slice return with nothing to borrow from. `fn empty() -> &[u8]` names a borrow that
// no parameter and no receiver supplies, which rustc refuses as E0106 (a missing
// lifetime); this build refuses it at registration and says which source was missing.
// The refusal is narrowed, not removed: a slice return whose source is a `&` parameter
// or the receiver is accepted (`conformance/corpus/items/slice_return_views.rs`), and
// this shape is the one that still does not work.
fn empty() -> &[u8] {
    &[]
}

fn main() {
    println!("{:?}", empty());
}
