// kind = "error"
// code = "E0382"
//
// A map walked by value is moved into the loop, as rustc moves it: the walk owns
// the table it empties, so naming the binding afterwards is `use of moved value`.
// `for (k, v) in &map` is the shape that leaves the binding alive.
// ---
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<i32, i32> = BTreeMap::new();
    m.insert(1, 10);
    for (k, v) in m {
        println!("{} {}", k, v);
    }
    println!("{}", m.len());
}
