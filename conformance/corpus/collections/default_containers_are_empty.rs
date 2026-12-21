// kind = "pass"
// stdout = "0 0 0 0 false\n"
// exit = 0
//
// `BTreeMap::default()`, `HashMap::default()` and `BTreeSet::default()` are the
// **empty** container — rustc's `Default` is `new`, not merely a valid value — so
// `len()` is 0, `get` finds nothing and `contains_key` is false. `serde_json`'s
// `MapImpl::default()` (`map.rs:53`) is the call this answers for `BTreeMap`.
// ---
use std::collections::{BTreeMap, HashMap, BTreeSet};

fn main() {
    let bm: BTreeMap<String, u8> = BTreeMap::default();
    let hm: HashMap<String, u8> = HashMap::default();
    let bs: BTreeSet<u8> = BTreeSet::default();
    let looked = match bm.get("k") {
        Some(_) => 1,
        None => 0,
    };
    println!("{} {} {} {} {}", bm.len(), hm.len(), bs.len(), looked, bm.contains_key("k"));
}
