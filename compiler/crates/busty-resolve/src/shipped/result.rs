//! `std::result`: the shipped `Result` the `?` in a body answers `From` with.

use super::{item, Area, Builtins};
use crate::Resolution;
use busty_store::Store;

pub(super) const AREA: Area = Area::names(&[], locate);

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.std_result = item(store, res, &["std", "result", "Result"]);
}
