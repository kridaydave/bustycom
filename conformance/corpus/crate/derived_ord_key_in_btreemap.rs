// kind = "pass"
// stdout = "4\nVersion { major: 0, minor: 0 } zero\nVersion { major: 1, minor: 2 } one-two\nVersion { major: 1, minor: 10 } one-ten\nVersion { major: 2, minor: 0 } two\nSome(\"one-two\")\nfalse\n"
// exit = 0
//
// A `BTreeMap` keyed by a struct whose `Ord` is derived: the table orders it by
// the comparator that derive wrote, which is the type's own ordering operators —
// the walk `Ord::cmp` makes — and not by the key's bytes, whose order is the machine's
// (a little-endian `u16` field would sort 256 below 1) rather than rustc's. The
// entries print in that order, so iteration is the assertion.
//
// The comparator's signature is `fn(&K, &K) -> i64` answering -1, 0 or 1: the
// runtime holds its address and every comparison it makes goes through it, which
// is why this case prints what rustc prints and not merely the right length.
// ---
use std::collections::BTreeMap;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Version { major: u8, minor: u8 }
fn main() {
    let mut versions: BTreeMap<Version, &str> = BTreeMap::new();
    versions.insert(Version { major: 1, minor: 10 }, "one-ten");
    versions.insert(Version::default(), "zero");
    versions.insert(Version { major: 1, minor: 2 }, "one-two");
    versions.insert(Version { major: 2, minor: 0 }, "two");
    println!("{}", versions.len());
    for (k, v) in &versions {
        println!("{:?} {v}", k);
    }
    println!("{:?}", versions.get(&Version { major: 1, minor: 2 }));
    println!("{}", versions.contains_key(&Version { major: 9, minor: 9 }));
}
