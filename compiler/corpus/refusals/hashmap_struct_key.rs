// A key this build cannot hash is refused where the map is made, not where it is
// first used: rustc accepts the map and refuses the first `insert` (`E0599`, no
// `Hash`), so this code is this compiler's own and is a named divergence.
use std::collections::HashMap;

struct Point {
    x: i64,
}

fn main() {
    let mut m: HashMap<Point, i64> = HashMap::new();
    m.insert(Point { x: 1 }, 2);
    println!("{}", m.len());
}
