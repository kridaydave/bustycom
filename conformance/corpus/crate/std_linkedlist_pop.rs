// kind = "pass"
// stdout = "back 5\n2\nfront 3\n1\nback 4\n0\nempty\n"
// exit = 0
//
// `pop_back` and `pop_front` drain the list from both ends until it is empty, and
// the length after each pop is the length of what is left. The last pop is on an
// empty list: `None`, not a value and not a crash.
// ---
use std::collections::LinkedList;

fn main() {
    let mut list: LinkedList<i64> = LinkedList::new();
    list.push_back(4);
    list.push_back(5);
    list.push_front(3);
    while !list.is_empty() {
        match list.pop_back() {
            Some(value) => println!("back {}", value),
            None => println!("back none"),
        }
        println!("{}", list.len());
        if list.len() == 0 {
            break;
        }
        match list.pop_front() {
            Some(value) => println!("front {}", value),
            None => println!("front none"),
        }
        println!("{}", list.len());
    }
    let empty = list.pop_front();
    match empty {
        Some(value) => println!("still {}", value),
        None => println!("empty"),
    }
}
