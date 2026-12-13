// kind = "pass"
// stdout = "3\n0 1 2 end\n"
// exit = 0
//
// `std::collections::LinkedList` is built as the structure rustc's is — a doubly
// linked list of separately allocated nodes, with the head, the tail and the length
// on the value — because order is the type's definition: a model that answered
// `len` and a walk without holding the order would pass every count and fail every
// program. Front to back is the order, `push_front` and `push_back` are the two
// ends, and `push_back` after two pushes reads `0 1 2`.
// ---
use std::collections::LinkedList;

fn main() {
    let mut l = LinkedList::new();
    l.push_back(1);
    l.push_back(2);
    l.push_front(0);
    println!("{}", l.len());
    for v in &l {
        print!("{v} ");
    }
    println!("end");
}
