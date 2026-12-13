// kind = "error"
// code = "E0382"
//
// `VacantEntry::insert(self, value)` takes the entry by value, so the binding is
// consumed by the first call and the second is rustc's use-of-moved-value. This
// build tracks the move through the method's by-value receiver, which is the same
// rule every by-value receiver here has.
// ---
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<i64, i64> = BTreeMap::new();
    if let Entry::Vacant(vacant) = map.entry(2) {
        vacant.insert(2);
        vacant.insert(3);
    }
    println!("{}", map.len());
}
