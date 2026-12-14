// kind = "pass"
// stdout = "words: cc b a aaa\n"
// exit = 0
//
// A `&str` element is two words in the block, and the loop binds the borrow rustc
// binds: the slot holds `{ptr, len}`, which the walk loads as a pair rather than
// as the single address a scalar's borrow is. Printing it is what proves the
// load: an address to the slot read as a `&str` would print the eight bytes of a
// length as text, and the order (`cc` above `b` above `aaa`, the map's text
// order) is the same comparator the pops use.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut words: BinaryHeap<&str> = BinaryHeap::new();
    words.push("b");
    words.push("aaa");
    words.push("a");
    words.push("cc");
    print!("words:");
    for w in &words {
        print!(" {w}");
    }
    println!("");
}
