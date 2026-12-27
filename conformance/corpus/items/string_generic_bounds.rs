// kind = "pass"
// stdout = "1 2\n"
// exit = 0
//
// ---
// `String` satisfies the comparison and hash traits rustc implements for it,
// including the generic-borrow form `serde_json::Map::get` writes:
// `String: Borrow<Q>, Q: ?Sized + Ord + Eq + Hash` instantiated at `Q = String`.
use std::borrow::Borrow;
use std::hash::Hash;
struct Map;
impl Map {
    pub fn get<Q>(&self, key: &Q) -> i32
    where
        String: Borrow<Q>,
        Q: ?Sized + Ord + Eq + Hash,
    {
        let _ = key;
        1
    }
}
fn check<T: Ord + Eq + Hash + PartialEq + PartialOrd>() -> i32 {
    2
}
fn main() {
    let m = Map;
    let k = "a".to_string();
    println!("{} {}", m.get(&k), check::<String>());
}
