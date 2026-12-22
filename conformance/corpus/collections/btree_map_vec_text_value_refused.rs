// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// A vector value: two buffers behind one slot, the vector's own and the text its
// single element holds. Before the value glue this printed `1` with `96 direct, 1
// indirect` bytes definitely lost; the release now runs the vector's glue over the
// table's column, which is the same call a dropped `Vec<String>` makes.
// ---
// A vector value: two buffers behind one slot, the vector's own and the text its
// single element holds. Measured before the gate widened, valgrind reported `96
// direct, 1 indirect` bytes definitely lost for this program.

use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut v: Vec<String> = Vec::new();
    v.push(String::from("a"));
    m.insert("k", v);
    println!("{}", m.len());
}
