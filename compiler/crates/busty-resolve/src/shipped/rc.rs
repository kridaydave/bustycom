//! `std::rc`: the single-threaded counted pointer and its weak handle.

use super::{item, Area, Builtins};
use crate::Resolution;
use busty_store::Store;

pub(super) const AREA: Area = Area::names(&[], locate);

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.rc = item(store, res, &["std", "rc", "Rc"]);
    out.rc_weak = item(store, res, &["std", "rc", "Weak"]);
}
