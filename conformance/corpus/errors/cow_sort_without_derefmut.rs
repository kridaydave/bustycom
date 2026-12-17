// kind = "error"
// code = "E0596"
//
// A `&mut self` method of `[T]`, through a `Deref` with no `DerefMut` beside it.
//
// `Cow` has no `DerefMut` — a `Cow` that wants to write has `to_mut()`, which
// may clone first — so `c.sort()` cannot borrow its bytes mutably. rustc finds
// the method at the dereference and refuses the borrow: `E0596`, "cannot borrow
// data in dereference of `Cow<'_, [u8]>` as mutable". The same code here, so a
// build that answers `sort` through the shared view, or that reports the name as
// missing (`E0599`), fails this case rather than passing it.
//
// The sibling of `errors/deref_dyn_target_without_derefmut.rs`, whose target is
// an object instead of a slice: the unsized targets declare no method rows, so
// the `&mut self` set of `[T]` and `str` is the build's own table, and it is
// what tells the walk to refuse the borrow rather than the name.
// ---
use std::borrow::Cow;

fn main() {
    let c: Cow<[u8]> = Cow::Owned(vec![3u8, 1, 2]);
    c.sort();
    println!("{}", c.len());
}
