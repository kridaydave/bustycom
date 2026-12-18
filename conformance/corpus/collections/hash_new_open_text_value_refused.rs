// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `HashMap` of `String` values"
// stdout = "1\n"
// exit = 0
// ---
// The same open path on the other table: `HashMap::new()`, settled by one insert,
// refused where the body ends. Measured with the guard asking only about `Ty::Adt`:
// printed `1`, `definitely lost: 1 bytes in 1 blocks`.

use std::collections::HashMap;

fn main() {
    let mut m = HashMap::new();
    m.insert("k", String::from("v"));
    println!("{}", m.len());
}
