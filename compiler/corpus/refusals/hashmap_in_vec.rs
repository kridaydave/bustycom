// `Vec<HashMap<K, V>>` would need element glue to give each table block back on
// `clear`, on `pop` and when the vector is freed, and this build has no drop
// glue: accepting the shape would leak one block per element.
use std::collections::HashMap;

fn main() {
    let mut rows: Vec<HashMap<i64, i64>> = Vec::new();
    rows.push(HashMap::new());
    println!("{}", rows.len());
}
