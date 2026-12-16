// A derived `Hash` + `Eq` key: two spellings of one value find one entry.
use std::collections::HashMap;
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    id: u32,
    region: char,
}
fn main() {
    let mut table: HashMap<Key, i32> = HashMap::new();
    table.insert(Key { id: 1, region: 'e' }, 10);
    table.insert(Key { id: 2, region: 'e' }, 20);
    let probe = Key { id: 1, region: 'e' };
    println!("{:?} {:?}", table.get(&probe), table.get(&Key { id: 9, region: 'w' }));
    println!("{}", table.len());
    table.insert(probe.clone(), 11);
    println!("{:?} {}", table.get(&probe), table.len());
}
