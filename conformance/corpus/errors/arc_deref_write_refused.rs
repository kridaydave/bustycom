// kind = "error"
// code = "E0594"
//
// A starred write through an `Arc`: `Rc` and `Arc` have no `DerefMut` — an `Arc`
// needs `get_mut` or a `MakeMut` first, and `Rc` has no mutable access at all — so
// the store is rustc's `E0594` ("cannot assign to data in an `Arc`"). Before this
// case the write was lowered as a plain store into the block the handle shares,
// which printed the new value: a silent wrong answer rather than a refusal.
// ---
fn main() {
    let mut a = std::sync::Arc::new(5i64);
    *a = 6;
    println!("{}", *a);
}
