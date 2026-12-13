// `RwLock::write` is the other side of the same wall as `read`: a writer's guard is
// a `&mut` out of a shared reference that only exclusion makes sound, and this
// build has no exclusion to offer — no second thread can exist (`std::thread` has
// no items here and a foreign item is not implemented) and nothing waits on a
// futex. Refused by name at the call rather than compiled into a mutable borrow
// nothing checked.
use std::sync::RwLock;

fn main() {
    let cell = RwLock::new(7);
    let mut write = cell.write().unwrap();
    *write = 40;
    println!("40");
}
