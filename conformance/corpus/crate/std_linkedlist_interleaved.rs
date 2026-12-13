// kind = "pass"
// stdout = "front -1\nback 3\n3\n0 1 2 end\n"
// exit = 0
//
// `push_front` and `push_back` are two ends of one list, and the pops take from the
// ends the pushes named: after `1 2 0 3 -1` pushed and one pop from each end, the
// front is `-1`, the back is `3` and what is left walks as `0 1 2`.
// ---
use std::collections::LinkedList;

fn main() {
    let mut list: LinkedList<i64> = LinkedList::new();
    list.push_back(1);
    list.push_back(2);
    list.push_front(0);
    list.push_back(3);
    list.push_front(-1);
    let front = list.pop_front();
    let back = list.pop_back();
    match front {
        Some(value) => println!("front {}", value),
        None => println!("front none"),
    }
    match back {
        Some(value) => println!("back {}", value),
        None => println!("back none"),
    }
    println!("{}", list.len());
    for item in &list {
        print!("{item} ");
    }
    println!("end");
}
