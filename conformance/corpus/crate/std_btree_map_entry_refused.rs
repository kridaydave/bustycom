// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
// phrase = "a `btree_map::Entry` method this build does not implement (`and_modify`)"
//
// A name on the entry type that this build does not answer is refused by name, as
// `or_insert`'s siblings always were — `and_modify`, `key`, `remove_entry`,
// `or_insert_with` — rather than answered with `E0599` that would claim the method
// does not exist on a type rustc gives it to.
//
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the call and never reaches them, which is what a `refuse` case records.
// ---
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<String, i64> = BTreeMap::new();
    map.insert("a".to_string(), 1);
    map.entry("a".to_string()).and_modify(|value| *value = *value + 1).or_insert(0);
    println!("{}", map.len());
}
