// A lookup's key is the map's own key type, not a string that reads like one:
// rustc's E0308.
use std::collections::HashMap;

fn main() {
    let counts: HashMap<i64, i64> = HashMap::new();
    println!("{}", counts.contains_key("one"));
}
