//! `core::mem`: the wrapper whose end of scope releases nothing.

use super::{item, Area, Builtins};
use crate::Resolution;
use busty_store::Store;

pub(super) const AREA: Area = Area::names(&[], locate);

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.manually_drop = item(store, res, &["core", "mem", "ManuallyDrop"]);
}
