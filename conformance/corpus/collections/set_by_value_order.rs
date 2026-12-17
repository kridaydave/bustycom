// kind = "pass"
// stdout = "1 2 3 4 6 7 \napple fig pear \napple \n1\n"
// exit = 0
//
// `for v in set` — rustc's `IntoIterator for BTreeSet<T>`, which moves each
// element out of the table in key order. Two things are pinned here and neither is
// visible in the numbers: the order is the table's own (the inserts are scrambled,
// so a walk of the ring's storage would print another one), and the element is
// *moved*, not borrowed and not copied — a `String` element's buffer goes back
// exactly once, which valgrind reads as no leak and no invalid free, and a `break`
// leaves the tail in the table for its own release.
//
// The count at the end is the binding's own: a loop that ended early took one
// element and the table gave the rest back on its way out.
// ---
use std::collections::BTreeSet;

fn main() {
    let mut s: BTreeSet<i64> = BTreeSet::new();
    for k in [7, 3, 1, 4, 2, 6] {
        s.insert(k);
    }
    for v in s {
        if v == 5 {
            continue;
        }
        print!("{} ", v);
    }
    println!("");

    let mut words: BTreeSet<String> = BTreeSet::new();
    for w in ["pear", "apple", "fig"] {
        words.insert(String::from(w));
    }
    for w in words {
        print!("{} ", w);
    }
    println!("");

    let mut taken: BTreeSet<String> = BTreeSet::new();
    for w in ["pear", "apple", "fig"] {
        taken.insert(String::from(w));
    }
    for w in taken {
        print!("{} ", w);
        if w == "apple" {
            break;
        }
    }
    println!("");

    let mut counted: BTreeSet<i32> = BTreeSet::new();
    for k in [4, 9, 2] {
        counted.insert(k);
    }
    let mut seen = 0;
    for v in counted {
        seen += 1;
        let _ = v;
        break;
    }
    println!("{}", seen);
}
