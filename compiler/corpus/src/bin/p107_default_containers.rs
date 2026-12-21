// `Default` on a container is rustc's empty value, not merely a valid one:
// `BTreeMap::default()`, `HashMap::default()` and `BTreeSet::default()` have no
// entries. `serde_json`'s `MapImpl::default()` (`map.rs:53`) is the call this
// answers for `BTreeMap`; the emptiness is read through `len`, `get` and
// `contains_key` rather than only checking that the call compiles.
use std::collections::{BTreeMap, HashMap, BTreeSet};
fn main() {
    let bm: BTreeMap<String, u8> = BTreeMap::default();
    let hm: HashMap<String, u8> = HashMap::default();
    let bs: BTreeSet<u8> = BTreeSet::default();
    let looked = match bm.get("k") { Some(_) => 1, None => 0 };
    println!("{} {} {} {} {}", bm.len(), hm.len(), bs.len(), looked, bm.contains_key("k"));
    let s: String = String::default();
    println!("{} {}", s.is_empty(), s.len());
}
