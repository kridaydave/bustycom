// kind = "pass"
// stdout = "100\n49 48 47 47 48 49 end\n2450\n100\n"
// exit = 0
//
// A hundred nodes, pushed half at each end, walked once: the length is 100, the
// walk visits 100 elements in order (the first three and the last three are printed,
// which is where a lost or reordered node shows), and the total is the sum of every
// value. A model that dropped a node at a push would read a different count here.
// ---
use std::collections::LinkedList;

fn main() {
    let mut list: LinkedList<i64> = LinkedList::new();
    for value in 0..50 {
        list.push_back(value);
        list.push_front(value);
    }
    println!("{}", list.len());
    let mut total = 0;
    let mut at = 0;
    for item in &list {
        if at < 3 || at > 96 {
            print!("{item} ");
        }
        total = total + *item;
        at = at + 1;
    }
    println!("end");
    println!("{}", total);
    println!("{}", at);
}
