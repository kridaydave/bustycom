// kind = "pass"
// stdout = "a 1\nc 3\n1 left\nhint 1 1\na 1b 2c 3\n"
// exit = 0
//
// `btree_map::Iter`: the walk as a value a program names, holds in a field and
// steps. `next` and `next_back` take from opposite ends of one range, `len` and
// `size_hint` count what is left, and the table is never moved: an immutable walk
// borrows it. `serde_json` names this type as the field of its own `Map::Iter`.
// ---
use std::collections::btree_map;
use std::collections::BTreeMap;

struct Walk<'a> {
    iter: btree_map::Iter<'a, String, u8>,
}

fn main() {
    let mut m: BTreeMap<String, u8> = BTreeMap::new();
    m.insert("a".to_string(), 1);
    m.insert("b".to_string(), 2);
    m.insert("c".to_string(), 3);
    let mut w = Walk { iter: m.iter() };
    match w.iter.next() {
        Some((k, v)) => println!("{} {}", k, v),
        None => println!("none"),
    }
    match w.iter.next_back() {
        Some((k, v)) => println!("{} {}", k, v),
        None => println!("none"),
    }
    println!("{} left", w.iter.len());
    let (low, high) = w.iter.size_hint();
    match high {
        Some(high) => println!("hint {} {}", low, high),
        None => println!("hint {} none", low),
    }
    for (k, v) in &m {
        print!("{} {}", k, v);
    }
    println!("");
}
