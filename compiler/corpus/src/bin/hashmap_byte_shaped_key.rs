// A map keyed by a struct whose bytes are its value: the key's whole layout is
// its fields and its fields are scalars, so the table compares two keys by
// `memcmp` and answers the same equality the derive does. This used to refuse
// (BUSTY002, "a `HashMap` keyed by `Point`") because the hash table took only
// scalar keys; it is supported now, so the case is a program whose output the
// differential test pins against rustc.
use std::collections::HashMap;

#[derive(Hash, PartialEq, Eq)]
struct Point {
    x: i64,
}

fn main() {
    let mut m: HashMap<Point, i64> = HashMap::new();
    m.insert(Point { x: 1 }, 2);
    m.insert(Point { x: 2 }, 5);
    println!("{}", m.len());
    println!("{:?}", m.get(&Point { x: 1 }));
    println!("{}", m.contains_key(&Point { x: 9 }));
}
