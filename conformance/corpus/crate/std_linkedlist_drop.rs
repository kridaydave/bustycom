// kind = "pass"
// stdout = "drop 1\ndrop 2\ndone\n1\ndrop 3\n"
// exit = 0
//
// A node owns its value, so emptying the list runs the element's destructor:
// `clear` drops `1` then `2` — front to back, as rustc's `clear` does — and the
// value pushed after it drops where the list itself does, at the end of `main`, so
// `3` is the last line. A model that freed the nodes without running their releases
// would print neither pair, and the count after `clear` is 0.
// ---
use std::collections::LinkedList;

struct Counted { tag: i64 }

impl Drop for Counted {
    fn drop(&mut self) {
        println!("drop {}", self.tag);
    }
}

fn main() {
    let mut cs: LinkedList<Counted> = LinkedList::new();
    cs.push_back(Counted { tag: 1 });
    cs.push_back(Counted { tag: 2 });
    cs.clear();
    cs.push_back(Counted { tag: 3 });
    println!("done");
    println!("{}", cs.len());
}
