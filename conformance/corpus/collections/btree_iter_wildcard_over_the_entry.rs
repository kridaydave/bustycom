// kind = "pass"
// stdout = "1\n2\n3\na\nb\nc\nborrowed 1\nborrowed 2\nborrowed 3\nmoved 1\nmoved 2\nmoved 3\n"
// exit = 0
//
// A wildcard in a map's pair head: `for (k, _)`, `for (_, v)` and `for (_, _)`, over
// `map.iter()`, over `&map` and over the map by value. rustc binds the half the head
// names and drops the half it does not, and every turn still steps the walk in key
// order — the same order the pair head with both names prints.
//
// This is one line of `simple_for_head`: it asked whether *both* sides of the tuple
// were names, and a `_` side answered no, which sent the loop down the binder `match`
// gives an arbitrary pattern. That binder walks the map as one name, which the map
// walk does not do, so `for (k, _) in map.iter()` refused with "a `for` loop over
// `&BTreeMap` is not implemented in this build" while the identical loop with `v`
// beside the `k` compiled. The sentence was false about the map and true about
// nothing: the entry is a pair, and `_` is the half of it the head does not name.
//
// The by-value loop is here because a wildcard side still has to *be* a local the
// walk fills — `_` binds nothing, so the value is dropped where rustc drops it, and
// the map gives its keys away exactly once.
// ---
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<u32, String> = BTreeMap::new();
    map.insert(3, "c".to_string());
    map.insert(1, "a".to_string());
    map.insert(2, "b".to_string());
    for (k, _) in map.iter() {
        println!("{}", k);
    }
    for (_, v) in map.iter() {
        println!("{}", v);
    }
    for (_, _) in map.iter() {}
    for (k, _) in &map {
        println!("borrowed {}", k);
    }
    for (k, _) in map {
        println!("moved {}", k);
    }
}
