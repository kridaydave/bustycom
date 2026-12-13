// kind = "pass"
// stdout = "2 1\n"
// exit = 0
//
// `alloc::collections::LinkedList` is the list `std::collections::LinkedList` re-exports.
// `pop_front` answers the first element pushed, which is the order the model keeps.
// ---
extern crate alloc;
use alloc::collections::LinkedList;

fn main() {
    let mut order: LinkedList<i64> = LinkedList::new();
    order.push_back(1);
    order.push_back(2);
    println!("{} {}", order.len(), order.pop_front().unwrap_or(0));
}
