// kind = "pass"
// stdout = "drop 1\ndrop 2\ncleared 0\ndone\ndrop 3\n"
// exit = 0
//
// The element owns both of its buffers through a `Box`: a `Box<Counted>` whose
// destructor must run and a `Box<Vec<i64>>` whose buffer must come back. This is
// the other side of `std_linkedlist_box_field`'s refusal — the recursion that
// refuses a `String` behind a `Box` must not refuse a box it can release, which is
// what `drop 1`/`drop 2` on clear and `drop 3` at the end of the binding measure.
// ---
use std::collections::LinkedList;

struct Counted {
    tag: i64,
}

impl Drop for Counted {
    fn drop(&mut self) {
        println!("drop {}", self.tag);
    }
}

struct Held {
    c: Box<Counted>,
    items: Box<Vec<i64>>,
}

fn main() {
    let mut list: LinkedList<Held> = LinkedList::new();
    let mut first: Vec<i64> = Vec::new();
    first.push(1);
    first.push(2);
    list.push_back(Held { c: Box::new(Counted { tag: 1 }), items: Box::new(first) });
    let mut second: Vec<i64> = Vec::new();
    second.push(3);
    list.push_back(Held { c: Box::new(Counted { tag: 2 }), items: Box::new(second) });
    list.clear();
    println!("cleared {}", list.len());
    let mut kept: LinkedList<Held> = LinkedList::new();
    let mut third: Vec<i64> = Vec::new();
    third.push(9);
    kept.push_back(Held { c: Box::new(Counted { tag: 3 }), items: Box::new(third) });
    println!("done");
}
