//! `core::mem`: the wrapper whose end of scope releases nothing, and the free
//! functions rustc's prelude puts in every module's scope.

use super::{value, Area, Builtins};
use crate::Resolution;
use busty_store::Store;

pub(super) const AREA: Area = Area::names(&[], locate);

/// The free functions rustc's prelude brings into scope with no `use` at all —
/// the whole of the prelude's value namespace, which is `core::mem`'s and nothing
/// else: `drop(x)` and `size_of::<T>()` resolve unqualified in rustc, `forget(x)`
/// and `swap(&mut a, &mut b)` do not. Read off rustc 1.99 by compiling each name
/// unqualified and again under `#![no_implicit_prelude]`, which is the control
/// that says the prelude rather than a path is what answered.
///
/// The list is the resolution mechanism's whole content: a name here resolves
/// where a bare value name resolves, after every module, block and item of the
/// crate has been asked, which is the precedence rustc gives a prelude name.
pub(crate) const PRELUDE_FREE_FNS: &[&str] = &["drop", "size_of", "size_of_val", "align_of", "align_of_val"];

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.manually_drop = super::item(store, res, &["core", "mem", "ManuallyDrop"]);
    for name in PRELUDE_FREE_FNS {
        if let Some(def) = value(store, res, &["core", "mem", name]) {
            out.prelude_values.push((name, def));
        }
    }
}
