// kind = "pass"
// stdout = "1:1 2:3 256:2 \n1:1 2:3 256:2 \n1:2 4294967296:1 4294967297:3 \n1:2 4294967296:1 \n1 2 256 \n"
// exit = 0
//
// A `BTreeMap` over an unsigned key wider than a byte ordered by its low byte: the
// comparator read the key's bytes with `memcmp`, which on a little-endian host reads
// the lowest byte first and therefore calls 256 less than 1. `1, 256, 2` printed
// `256:2 1:1 2:3` where rustc prints `1:1 2:3 256:2`. Every unsigned width shares the
// one comparator and the one bug, so each width is its own line and fails on its own:
// `u32` (`1` vs `256`, byte 1), `u16` (the same shape one width down), `u64` and
// `usize` (byte 4 alone, `1` against `2**32`), and a `BTreeSet<u32>` — the same table
// at value width 0 — whose iteration order is its definition.
// ---
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let mut m: BTreeMap<u32, u32> = BTreeMap::new();
    m.insert(1, 1);
    m.insert(256, 2);
    m.insert(2, 3);
    for (k, v) in m.iter() {
        print!("{}:{} ", k, v);
    }
    println!("");

    let mut w: BTreeMap<u16, u16> = BTreeMap::new();
    w.insert(256, 2);
    w.insert(1, 1);
    w.insert(2, 3);
    for (k, v) in w.iter() {
        print!("{}:{} ", k, v);
    }
    println!("");

    let mut q: BTreeMap<u64, u64> = BTreeMap::new();
    q.insert(4294967296, 1);
    q.insert(1, 2);
    q.insert(4294967297, 3);
    for (k, v) in q.iter() {
        print!("{}:{} ", k, v);
    }
    println!("");

    let mut u: BTreeMap<usize, usize> = BTreeMap::new();
    u.insert(4294967296, 1);
    u.insert(1, 2);
    for (k, v) in u.iter() {
        print!("{}:{} ", k, v);
    }
    println!("");

    let mut s: BTreeSet<u32> = BTreeSet::new();
    s.insert(256);
    s.insert(1);
    s.insert(2);
    for v in &s {
        print!("{} ", v);
    }
    println!("");
}
