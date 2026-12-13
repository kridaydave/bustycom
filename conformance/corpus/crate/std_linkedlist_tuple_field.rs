// kind = "refuse"
// code = "BUSTY002"
// stdout = "0\n"
// exit = 0
//
// The `String` here is inside a tuple field, the third container shape that reaches
// the element predicate: a `Box` (`std_linkedlist_box_field`), an `Adt` field
// (`std_linkedlist_string_field`), and a tuple. Each one exists because the
// predicate is one recursive function over `Ty` — a shape that answers "no" without
// looking is how a `Box<String>` element leaked 80 bytes in 20 blocks. Refused
// rather than answered. The stdout is what rustc prints for the day the release
// frees a `String` and this becomes a `pass`.
// ---
use std::collections::LinkedList;

struct Nested {
    pair: (i64, String),
    n: i64,
}

fn main() {
    let mut list: LinkedList<Nested> = LinkedList::new();
    list.push_back(Nested { pair: (1, String::from("abcd")), n: 0 });
    list.clear();
    println!("{}", list.len());
}
