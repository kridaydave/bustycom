// kind = "pass"
// stdout = "a 6\nb 7\na 6b 7\n"
// exit = 0
//
// `btree_map::IterMut` — `map.iter_mut()` as a value: the pair `(&K, &mut V)`, so
// the key is read and the value written in place.
// ---
use std::collections::{btree_map, BTreeMap};

struct IterMut<'a> {
    iter: btree_map::IterMut<'a, String, u8>,
}

fn main() {
    let mut m: BTreeMap<String, u8> = BTreeMap::new();
    m.insert("a".to_string(), 1);
    m.insert("b".to_string(), 2);
    {
        let mut it = IterMut { iter: m.iter_mut() };
        loop {
            match it.iter.next() {
                Some((k, v)) => {
                    *v += 5;
                    println!("{} {}", k, *v);
                }
                None => break,
            }
        }
    }
    for (k, v) in &m {
        print!("{} {}", k, v);
    }
    println!("");
}
