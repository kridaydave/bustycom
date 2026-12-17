// kind = "pass"
// stdout = "Some(10) None\n2\nSome(11) 2\nSome(11)\n1\n"
// exit = 0
//
// A `HashMap` keyed by a struct that derives `Hash` and `Eq`, with no padding: the
// layout's size is the sum of its fields', every field is a scalar, so the key's
// bytes *are* its value and the table's hash-and-`memcmp` answers the derived
// `Hash` and `PartialEq` rather than something else. A key with padding is
// refused by name, because two equal values can hold different padding bytes and
// the table would then keep two entries for one key.
//
// Two spellings of one key find one entry, a lookup by a fresh key the table never
// stored is a hit, and an absent key is `None` — the three things a hash table
// exists to answer.
// ---
use std::collections::HashMap;
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key { id: u32, region: char }
fn main() {
    let mut table: HashMap<Key, i32> = HashMap::new();
    table.insert(Key { id: 1, region: 'e' }, 10);
    table.insert(Key { id: 2, region: 'e' }, 20);
    let probe = Key { id: 1, region: 'e' };
    println!("{:?} {:?}", table.get(&probe), table.get(&Key { id: 9, region: 'w' }));
    println!("{}", table.len());
    table.insert(probe.clone(), 11);
    println!("{:?} {}", table.get(&probe), table.len());
    println!("{:?}", table.remove(&probe));
    println!("{}", table.len());
}
