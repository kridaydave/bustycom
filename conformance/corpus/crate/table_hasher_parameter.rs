// kind = "pass"
// stdout = "2 1 2 0 1\n"
// exit = 0
//
// A table's hasher parameter. rustc's `HashMap<K, V, S>` and `HashSet<T, S>`
// declare one final parameter defaulted to `RandomState`, which is why serde
// writes `impl<K, V, S> Serialize for HashMap<K, V, S>` and names
// `HashMap<K, V, BuildHasherDefault<F>>` in a public signature. A build whose
// model carried only the key and the value refused every such spelling with
// `E0107: wrong number of type arguments`, on a program rustc compiles.
//
// The defaulted and the written spellings are both here, and the two generic
// readers print a real table's length, so a build that dropped the argument on
// the floor or resolved the default to a type with no table behind it prints a
// different line rather than passing.
// ---
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};

type Seeded = HashMap<u32, u32, RandomState>;
type SeededSet = HashSet<u32, RandomState>;

fn len_with<K, V, S>(map: &HashMap<K, V, S>) -> usize {
    map.len()
}

fn set_len_with<T, S>(set: &HashSet<T, S>) -> usize {
    set.len()
}

fn named(_m: &Seeded, _s: &SeededSet) -> usize {
    0
}

fn main() {
    let mut map: HashMap<u32, u32> = HashMap::new();
    map.insert(1, 10);
    map.insert(2, 20);
    let mut set: HashSet<u32> = HashSet::new();
    set.insert(9);
    let other: Seeded = HashMap::new();
    let other_set: SeededSet = HashSet::new();
    println!("{} {} {} {} {}", len_with(&map), set_len_with(&set), map.len(), named(&other, &other_set), set.len());
}
