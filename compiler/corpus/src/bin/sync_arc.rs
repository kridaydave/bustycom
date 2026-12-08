// `std::sync::Arc`: a value on the heap with a reference count, cloned handle by
// handle and released when a program drops one. The count is read back after each
// change, and the value is read through the handle.
use std::mem::drop;
use std::sync::Arc;

struct Payload {
    id: i64,
    weight: i64,
}

fn main() {
    let shared = Arc::new(Payload { id: 7, weight: 3 });
    println!("{}", Arc::strong_count(&shared));
    let second = Arc::clone(&shared);
    let third = Arc::clone(&shared);
    println!("{}", Arc::strong_count(&shared));
    println!("{}", Arc::ptr_eq(&shared, &second));
    println!("{}", (*shared).id + (*second).weight);
    drop(third);
    println!("{}", Arc::strong_count(&shared));
    drop(second);
    println!("{}", Arc::strong_count(&shared));
}
