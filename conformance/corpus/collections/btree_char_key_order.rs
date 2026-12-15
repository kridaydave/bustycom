// kind = "pass"
// stdout = "a:a z:z é:e Ā:A \na z Ā \n"
// exit = 0
//
// A `char` key is a four-byte scalar whose order is its code point, so `a` (0x61)
// sorts below `é` (0xe9) below `Ā` (0x100) — rustc's order. Read as bytes with
// `memcmp` on a little-endian host the low byte decides, and `Ā`'s low byte is zero:
// it sorted ahead of `a` and the map printed `Ā a z é`. Pinned here on the map and on
// a `BTreeSet<char>`, whose `key_at` walk is the same comparator.
// ---
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let mut m: BTreeMap<char, char> = BTreeMap::new();
    m.insert('z', 'z');
    m.insert('\u{100}', 'A');
    m.insert('a', 'a');
    m.insert('\u{e9}', 'e');
    for (k, v) in m.iter() {
        print!("{}:{} ", k, v);
    }
    println!("");

    let mut s: BTreeSet<char> = BTreeSet::new();
    s.insert('z');
    s.insert('\u{100}');
    s.insert('a');
    for v in &s {
        print!("{} ", v);
    }
    println!("");
}
