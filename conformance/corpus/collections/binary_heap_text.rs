// kind = "pass"
// stdout = "5: cc b ab aaa a\ntrue\n"
// exit = 0
//
// A `&str` element orders by its text, not by the two words that carry it: the
// runtime is told the element's kind is the map's text kind (0), so `cc` leaves
// before `b` and `ab` before `aaa` — the same order `BTreeMap<&str, _>` answers,
// from the same comparator. The heap owns no text: every element borrows a
// literal, so draining it to empty frees the block and nothing else.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut words: BinaryHeap<&str> = BinaryHeap::new();
    words.push("b");
    words.push("aaa");
    words.push("a");
    words.push("cc");
    words.push("ab");
    print!("{}:", words.len());
    while let Some(w) = words.pop() {
        print!(" {w}");
    }
    println!("");
    println!("{}", words.is_empty());
}
