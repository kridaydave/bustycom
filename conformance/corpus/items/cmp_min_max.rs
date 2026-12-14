// kind = "pass"
// stdout = "3 9 5\n-7 2 -7\n3 4 4\nb z q\napple peach peach\n3 3\n13\n2 1\n"
// exit = 0
//
// `core::cmp::min`/`max` are the two generic functions five of the tree's crates
// reach for (`cmp::min` in `serde_json`, `clap_builder`, `serde`, `serde_core`,
// `memchr`, `proc-macro2`, `syn`, `csv`), so the pair is one name short of the
// dependency graph, not a nicety. Three elements per type differ only in the
// compared field, and the tie takes the first argument in both — `min(v, v)` and
// `max(v, v)` answer their own first parameter, which is observable only when the
// two are equal but not identical.
// The last line is the reason the two spellings are one type: `core::cmp::max`
// and `std::cmp::min` are the shipped module and its re-export, so a crate may
// write either, and a case that pinned one spelling would miss the other.
// ---
use core::cmp::{max, min};

fn main() {
    let a = 3u8;
    let b = 9u8;
    let c = 5u8;
    println!("{} {} {}", min(a, b), max(a, b), min(b, c));
    let a = -7i64;
    let b = 2i64;
    let c = -7i64;
    println!("{} {} {}", min(a, b), max(a, b), min(a, c));
    let a = 4u128;
    let b = 3u128;
    let c = 4u128;
    println!("{} {} {}", min(a, b), max(a, b), max(b, c));
    let a = 'q';
    let b = 'b';
    let c = 'z';
    println!("{} {} {}", min(a, b), max(b, c), min(c, a));
    let a = "pear";
    let b = "apple";
    let c = "peach";
    println!("{} {} {}", min(a, b), max(b, c), min(c, a));
    println!("{} {}", min(3usize, 3usize), max(3usize, 3usize));
    let one = 9u32;
    let two = 2u32;
    println!("{}", min(one, two) + one + two);
    println!("{} {}", core::cmp::max(1u16, 2u16), std::cmp::min(2u16, 1u16));
}
