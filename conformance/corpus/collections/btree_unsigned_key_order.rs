// kind = "pass"
// stdout = "1 4\n5 2\n256 1\n65535 5\n70000 3\n7 2\n1099511627776 1\n18446744073709551615 3\na m z é \n"
// exit = 0
//
// An unsigned multi-byte key orders by its highest differing byte. This was wrong
// for every unsigned key wider than a byte — and for `char`, which is a `u32` —
// because the comparator answered `memcmp`, which reads the lowest byte first on a
// little-endian host: `256` sorted below `1`, and the tree's binary search then
// failed to find keys it held. The signed arm was always right, which is why only
// the unsigned cases are here: `1`, `5`, `256`, `65535`, `70000` cross the first
// and second byte boundaries, `2^40` and `u64::MAX` the fifth and eighth, and
// `a < m < z < é` proves the `char` key reads the same width the scalar does.
// ---
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let mut m: BTreeMap<u32, i64> = BTreeMap::new();
    m.insert(256u32, 1);
    m.insert(5u32, 2);
    m.insert(70000u32, 3);
    m.insert(1u32, 4);
    m.insert(65535u32, 5);
    for (k, v) in &m {
        println!("{k} {v}");
    }
    let mut high: BTreeMap<u64, i64> = BTreeMap::new();
    high.insert(1u64 << 40, 1);
    high.insert(7u64, 2);
    high.insert(u64::MAX, 3);
    for (k, v) in &high {
        println!("{k} {v}");
    }
    let mut s: BTreeSet<char> = BTreeSet::new();
    s.insert('z');
    s.insert('a');
    s.insert('é');
    s.insert('m');
    for c in &s {
        print!("{c} ");
    }
    println!("");
}
