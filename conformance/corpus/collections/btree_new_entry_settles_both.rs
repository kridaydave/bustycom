// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// TLDR: `entry(k).or_insert(v)` names both arguments in one expression — the key
// from `entry`, the value from `or_insert` — and the open `Entry<K, ?1>` it builds
// between the two carries the still-open value through one call.
//
// The second line is the ordinary path on the same table, which proves the entry
// settled the pair rather than the constructor having guessed at it.
// ---
use std::collections::BTreeMap;

fn main() {
    let mut versions = BTreeMap::new();
    versions.entry("a").or_insert(3u32);
    versions.insert("b", 4u32);
    println!("{}", versions.len());
}
