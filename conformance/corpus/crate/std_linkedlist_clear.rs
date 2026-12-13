// kind = "pass"
// stdout = "0\n0\n1\n9 end\n"
// exit = 0
//
// `clear` frees every node and leaves an empty list that is usable again: the
// length is 0 after each clear, and a push after one lands at `9` with a length of
// 1. The list is dropped at the end of `main`, so a `clear` that left a node
// reachable or freed one twice is a failure this case sees.
// ---
use std::collections::LinkedList;

fn main() {
    let mut list: LinkedList<i64> = LinkedList::new();
    list.push_back(1);
    list.push_back(2);
    list.push_front(0);
    list.clear();
    println!("{}", list.len());
    list.push_back(7);
    list.push_front(6);
    list.clear();
    println!("{}", list.len());
    list.push_back(9);
    println!("{}", list.len());
    for item in &list {
        print!("{item} ");
    }
    println!("end");
}
