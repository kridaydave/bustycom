// kind = "pass"
// stdout = "101\na 101b 2\n"
// exit = 0
//
// `btree_map::ValuesMut` — `map.values_mut()` as a value. The item is `&mut V`, so
// a write through it is the table's, which the walk back over the map shows.
// ---
use std::collections::{btree_map, BTreeMap};

struct ValuesMut<'a> {
    iter: btree_map::ValuesMut<'a, String, u8>,
}

fn main() {
    let mut m: BTreeMap<String, u8> = BTreeMap::new();
    m.insert("a".to_string(), 1);
    m.insert("b".to_string(), 2);
    {
        let mut vm = ValuesMut { iter: m.values_mut() };
        match vm.iter.next() {
            Some(v) => {
                *v += 100;
                println!("{}", *v)
            }
            None => println!("none"),
        }
    }
    for (k, v) in &m {
        print!("{} {}", k, v);
    }
    println!("");
}
