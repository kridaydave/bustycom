// kind = "refuse"
// code = "BUSTY002"
// stdout = "0\n"
// exit = 0
//
// The `String` in this element is behind a `Box`, one field deeper than the
// `std_linkedlist_string_field` case: the same refusal has to reach it, because a
// predicate that answers "no" without looking through a container is how this shape
// leaked once — 80 bytes in 20 blocks, with the list compiled and the program
// printing `0`. Refused rather than answered. The stdout is what rustc prints for
// the day the struct release frees a `String` and this becomes a `pass`.
// ---
use std::collections::LinkedList;

struct Boxed {
    name: Box<String>,
    n: i64,
}

fn main() {
    let mut list: LinkedList<Boxed> = LinkedList::new();
    for i in 0..20 {
        list.push_back(Boxed { name: Box::new(String::from("abcd")), n: i });
    }
    list.clear();
    println!("{}", list.len());
}
