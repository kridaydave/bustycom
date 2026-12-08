// `HashMap::new()` carries neither the key's type nor the value's, so the
// annotation is where both come from: rustc's E0282.
use std::collections::HashMap;

fn main() {
    let m = HashMap::new();
    println!("{}", 1);
}
