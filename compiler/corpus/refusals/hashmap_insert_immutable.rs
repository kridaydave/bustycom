// `insert` takes `&mut self`, so the binding has to be `mut`: rustc's E0596.
use std::collections::HashMap;

fn main() {
    let m: HashMap<i64, i64> = HashMap::new();
    m.insert(1, 2);
    println!("{}", 1);
}
