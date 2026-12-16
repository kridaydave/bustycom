// A map: insert, overwrite, `get`, `get_mut`, `contains_key`, `remove`, key order.
use std::collections::BTreeMap;
fn main() {
    let mut counts: BTreeMap<String, i32> = BTreeMap::new();
    counts.insert(String::from("b"), 1);
    counts.insert(String::from("a"), 1);
    counts.insert(String::from("b"), 5);
    println!("{} {}", counts.len(), counts.contains_key("a"));
    if let Some(v) = counts.get_mut("a") {
        *v += 41;
    }
    let a = counts.get("a").unwrap_or(&0);
    println!("{} {:?}", a, counts.get("zz"));
    counts.remove("b");
    for (k, v) in &counts {
        println!("{k}={v}");
    }
}
