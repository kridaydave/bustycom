// kind = "refuse"
// code = "BUSTY002"
// stdout = "0\n"
// exit = 0
//
// An element whose layout holds a `String` refuses by name: this build's struct
// release has no `String` arm anywhere, so a node's value would leak the buffer.
// Refused rather than answered, because a leak is not a value. The stdout is what
// rustc prints for the day the struct release frees a `String` field and this
// becomes a `pass`.
// ---
use std::collections::LinkedList;

struct Named {
    name: String,
    n: i64,
}

fn main() {
    let mut list: LinkedList<Named> = LinkedList::new();
    list.push_back(Named { name: String::from("a"), n: 1 });
    list.push_back(Named { name: String::from("b"), n: 2 });
    list.clear();
    println!("{}", list.len());
}
