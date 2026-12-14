//! `std::option`: the shipped `Option`, which the checker reads as its own
//! tag-and-payload type.

use super::{item, Area, Builtins};
use crate::Resolution;
use busty_store::Store;

pub(super) const AREA: Area = Area::names(&[], locate);

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.option = item(store, res, &["std", "option", "Option"]);
}
