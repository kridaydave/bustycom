//! `std::sync`: the locking types and the atomic ordering a compare-exchange
//! is written with.

use super::{item, Area, Builtins};
use crate::Resolution;
use busty_store::Store;

pub(super) const AREA: Area = Area::names(&[], locate);

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.ordering = item(store, res, &["std", "sync", "atomic", "Ordering"]);
    out.arc = item(store, res, &["std", "sync", "Arc"]);
    out.mutex = item(store, res, &["std", "sync", "Mutex"]);
    out.mutex_guard = item(store, res, &["std", "sync", "MutexGuard"]);
    out.rwlock = item(store, res, &["std", "sync", "RwLock"]);
    out.rwlock_read_guard = item(store, res, &["std", "sync", "RwLockReadGuard"]);
    out.rwlock_write_guard = item(store, res, &["std", "sync", "RwLockWriteGuard"]);
    out.arc_weak = item(store, res, &["std", "sync", "Weak"]);
    out.once_lock = item(store, res, &["std", "sync", "OnceLock"]);
    out.poison_error = item(store, res, &["std", "sync", "PoisonError"]);
}
