//! `std::borrow`: `ToOwned`, and the `Cow` the checker reads through.

use busty_store::Store;

use super::{item, value, Area, Builtins, TraitRow};
use crate::Resolution;

pub(super) const AREA: Area = Area {
    qualifiers: &[],
    traits: &[TraitRow::prelude_only("ToOwned").provides(&["to_owned", "clone_into"])],
    locate: Some(locate),
    signature: None,
};

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.cow = item(store, res, &["std", "alloc", "borrow", "Cow"]);
    out.from_utf8_lossy = value(store, res, &["std", "alloc", "borrow", "from_utf8_lossy"]);
}
