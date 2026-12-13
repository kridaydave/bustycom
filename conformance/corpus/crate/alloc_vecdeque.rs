// kind = "pass"
// stdout = "2 1\n"
// exit = 0
//
// `alloc::collections::VecDeque` is the deque `std::collections::VecDeque` re-exports.
// `pop_front` answers the first element pushed, which is the order the model keeps.
// ---
extern crate alloc;
use alloc::collections::VecDeque;

fn main() {
    let mut queue: VecDeque<i64> = VecDeque::new();
    queue.push_back(1);
    queue.push_back(2);
    println!("{} {}", queue.len(), queue.pop_front().unwrap_or(0));
}
