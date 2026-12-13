// kind = "pass"
// stdout = "3 5 7 \n1 3 \n9 \n1 3 5 7 9 \n3 5 \n(empty above)\n(empty above)\nfig \n"
// exit = 0
//
// `BTreeSet::range`: the table is a sorted array, so a range is two binary
// searches on the keys the table already compares and then the same walk. The
// case pins all four ends rustc's `RangeBounds` gives it — a start and an end,
// an end alone, a start alone, and neither, which is the whole table — plus the
// inclusive end, whose upper bound is "the first key after b" rather than "the
// first key at b".
//
// The edges are where a range goes wrong quietly: `4..4` and `10..` are empty
// and must print nothing rather than the neighbouring entries, and a range over
// borrowed text (`"b".."p"`) must order by content, which is the only reason a
// `&str` key's slot holds a pointer and a length rather than a value.
// ---
use std::collections::BTreeSet;

fn main() {
    let mut s: BTreeSet<i64> = BTreeSet::new();
    s.insert(5);
    s.insert(1);
    s.insert(9);
    s.insert(3);
    s.insert(7);
    for v in s.range(3..8) {
        print!("{v} ");
    }
    println!("");
    for v in s.range(..4) {
        print!("{v} ");
    }
    println!("");
    for v in s.range(8..) {
        print!("{v} ");
    }
    println!("");
    for v in s.range(..) {
        print!("{v} ");
    }
    println!("");
    for v in s.range(3..=5) {
        print!("{v} ");
    }
    println!("");
    for v in s.range(4..4) {
        print!("{v} ");
    }
    println!("(empty above)");
    for v in s.range(10..) {
        print!("{v} ");
    }
    println!("(empty above)");
    let mut words: BTreeSet<&str> = BTreeSet::new();
    words.insert("pear");
    words.insert("apple");
    words.insert("fig");
    for w in words.range("b".."p") {
        print!("{w} ");
    }
    println!("");
}
