// kind = "pass"
// stdout = "cloned len 2\nclone a 1\nclone b 2\norig a 1\norig b 2\nsum 3\n"
// exit = 0
// ---
// `btree_map::Iter::clone` copies the walk's three words — the table's block
// and the two cursors — into a walk that steps independently, which is what
// serde_json's `#[derive(Clone)]` on `map::Iter` writes at `map.rs:1067` as
// `self.iter.clone()`. Both walks cover the same table and neither disturbs the
// other's cursor.
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, i64> = BTreeMap::new();
    m.insert(String::from("a"), 1);
    m.insert(String::from("b"), 2);
    let it = m.iter();
    let c = it.clone();
    println!("cloned len {}", c.len());
    for (k, v) in c {
        println!("clone {} {}", k, v);
    }
    let mut n = 0;
    for (k, v) in it {
        println!("orig {} {}", k, v);
        n += v;
    }
    println!("sum {}", n);
}
