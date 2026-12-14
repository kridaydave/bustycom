//! `std::cell` / `core::cell`: the place whose contents may change under a shared
//! borrow, and the two guards a `RefCell` hands out.
//!
//! `Cell` and `UnsafeCell` are ordinary source types in the splice — `get`/`set`
//! are the backend's load and store at the value's own width, and `UnsafeCell::get`
//! is the value's own address — so nothing here answers for them. The two guards
//! are builtin rows because their release is the borrow count: `Ref`'s end takes
//! one off the cell's `Cell<isize>` and `RefMut`'s clears it, emitted by
//! `busty-codegen` in the guard's own glue. A floor `Drop` body could say the same
//! thing and cannot be emitted for it — the item pass compiles a floor body when a
//! call reaches it, and a value's glue names the drop symbol directly.

use super::{item, Area, Builtins};
use crate::Resolution;
use busty_store::Store;

pub(super) const AREA: Area = Area::names(&[], locate);

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.ref_guard = item(store, res, &["std", "cell", "Ref"]);
    out.ref_mut_guard = item(store, res, &["std", "cell", "RefMut"]);
}
