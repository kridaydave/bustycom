// kind = "pass"
// stdout = "5\n0:2 1:2 2:2 3:2 4:2 end\n0\n1\n"
// exit = 0
//
// An element that owns a buffer is released where the list empties: each `Bag`'s
// `Vec` goes back to the allocator when `clear` takes its node, and the list is
// usable again afterwards (`1` element, then `0`). The walk reads through the
// reference, so `b.items.len()` is the element's own vector.
// ---
use std::collections::LinkedList;

struct Bag { items: Vec<i64>, tag: i64 }

fn main() {
    let mut bs: LinkedList<Bag> = LinkedList::new();
    for i in 0..5 {
        let mut items: Vec<i64> = Vec::new();
        items.push(i);
        items.push(i * 2);
        bs.push_back(Bag { items, tag: i });
    }
    println!("{}", bs.len());
    for b in &bs {
        print!("{}:{} ", b.tag, b.items.len());
    }
    println!("end");
    bs.clear();
    println!("{}", bs.len());
    let mut again: LinkedList<Bag> = LinkedList::new();
    let mut v: Vec<i64> = Vec::new();
    v.push(9);
    again.push_back(Bag { items: v, tag: 9 });
    println!("{}", again.len());
}
