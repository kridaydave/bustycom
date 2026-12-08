// A value that owns a buffer needs element glue to give it back, and the map's
// free walks its table's blocks and nothing inside them, so this shape would leak
// one block per entry alive at drop.
use std::collections::HashMap;

struct Cache {
    inner: HashMap<i64, i64>,
}

fn main() {
    let mut c: HashMap<i64, Cache> = HashMap::new();
    c.insert(1, Cache { inner: HashMap::new() });
    println!("{}", c.len());
}
