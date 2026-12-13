// kind = "pass"
// stdout = "true\ntrue\nfalse\n2 true true\ntrue\n1 true false\nfalse\n1\n"
// exit = 0
//
// A forced collision: `5` and `13` are the two keys whose FNV-1a hash over their
// four little-endian bytes lands on slot 0 of the table's first eight slots, so a
// table of two entries holds both in one probe sequence and a linear probe is the
// only thing that can find the second. Dedup is therefore proved by behaviour
// rather than by a lucky layout: the third insert is one of those two keys again
// and must answer `false` without growing the length.
//
// The rest of the row is the property that separates an open-addressed table from
// a list of keys: `remove` of a key that is there answers `true` and leaves the
// colliding partner findable through the tombstone it left behind, `remove` of a
// key that is not there answers `false` and leaves the length alone, and the
// duplicate insert that answers `false` leaves it alone too.
//
// Every number is independent of the table's order, so the row is rustc's bytes.
// ---
use std::collections::HashSet;

fn main() {
    let mut s: HashSet<i32> = HashSet::new();
    println!("{}", s.insert(5));
    println!("{}", s.insert(13));
    println!("{}", s.insert(5));
    println!("{} {} {}", s.len(), s.contains(&5), s.contains(&13));
    println!("{}", s.remove(&13));
    println!("{} {} {}", s.len(), s.contains(&5), s.contains(&13));
    println!("{}", s.remove(&99));
    println!("{}", s.len());
}
