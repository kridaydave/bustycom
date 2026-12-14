//! `std::collections`: the tables a runtime owns and the compiler reaches
//! through its own methods.

use super::{item, Area, Builtins};
use crate::Resolution;
use busty_store::Store;

pub(super) const AREA: Area = Area::names(&[], locate);

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.hashmap = item(store, res, &["std", "collections", "HashMap"]);
    out.map_entry = item(store, res, &["std", "collections", "Entry"]);
    out.btreemap = item(store, res, &["std", "collections", "BTreeMap"]);
    out.btreeset = item(store, res, &["std", "collections", "BTreeSet"]);
    out.hashset = item(store, res, &["std", "collections", "HashSet"]);
    out.linkedlist = item(store, res, &["std", "collections", "LinkedList"]);
    out.vecdeque = item(store, res, &["std", "collections", "VecDeque"]);
    out.binary_heap = item(store, res, &["std", "collections", "BinaryHeap"]);
}
