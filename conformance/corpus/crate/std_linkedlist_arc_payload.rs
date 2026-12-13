// kind = "pass"
// stdout = "51\n0\n1\n"
// exit = 0
//
// `Arc<String>` is a payload behind a pointer too, and it must **not** be refused:
// a reference count is exactly the mechanism `Mutex` lacks — the glue decrements,
// and the release at zero runs the inner value's. The last line is the proof of that
// claim rather than of the list: `strong_count` is 1 after the list held a clone and
// was cleared, so the clone gave its count back and the block was released once.
// ---
use std::collections::LinkedList;
use std::sync::Arc;

fn main() {
    let mut list: LinkedList<Arc<String>> = LinkedList::new();
    for i in 0..50 {
        list.push_back(Arc::new(String::from("abcd")));
    }
    let shared = Arc::new(String::from("shared"));
    list.push_back(Arc::clone(&shared));
    println!("{}", list.len());
    list.clear();
    println!("{}", list.len());
    println!("{}", Arc::strong_count(&shared));
}
