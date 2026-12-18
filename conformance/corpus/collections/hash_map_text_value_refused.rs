// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `HashMap` of `String` values"
// stdout = "1\n"
// exit = 0
// ---
// The same value question on the other table: `HashMap`'s free is the same walk
// over its blocks, and this program leaked `definitely lost: 1 bytes in 1 blocks`
// before the gate asked it.

use std::collections::HashMap;

fn main() {
    let mut m: HashMap<&str, String> = HashMap::new();
    m.insert("k", String::from("v"));
    println!("{}", m.len());
}
