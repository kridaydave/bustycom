// kind = "pass"
// stdout = "0\n1\n2\n3\n2\n1\n0\n"
// exit = 0
//
// `len` is the list's own count, not a walk: it is right at every point a push,
// a pop and a `clear` leave the list at, including the empty list `new` answers.
// ---
use std::collections::LinkedList;

fn main() {
    let mut list: LinkedList<u64> = LinkedList::new();
    println!("{}", list.len());
    list.push_front(1);
    println!("{}", list.len());
    list.push_back(2);
    println!("{}", list.len());
    list.push_back(3);
    println!("{}", list.len());
    list.pop_front();
    println!("{}", list.len());
    list.pop_back();
    println!("{}", list.len());
    list.clear();
    println!("{}", list.len());
}
