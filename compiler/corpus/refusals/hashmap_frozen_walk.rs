// A `for` loop over `&map` holds the map for the body's check: an `insert` in the
// body would rehash the table the walk is reading. rustc's E0502.
use std::collections::HashMap;

fn main() {
    let mut m: HashMap<i64, i64> = HashMap::new();
    m.insert(1, 2);
    for (_k, v) in &m {
        m.insert(*v, 3);
    }
    println!("{}", m.len());
}
