// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// An owned key beside an owned value. The `String` key was never the refusal — the
// table copies a text key's bytes into its own block and frees them with it — and
// the value now goes back through its own glue at the table's drop. The pair is one
// public API (`Map<String, Value>` in serde_json 1.0.157 is exactly this shape), so
// the row is here rather than beside the borrowed-key cases.
// ---
// An owned key beside an owned value. The `String` key is not the refusal: the
// table copies a text key's bytes into its own block and frees them with it, which
// is why `BTreeSet<String>` runs valgrind-clean. The value is: measured before the
// gate widened, this program printed `1` and valgrind reported `definitely lost: 1
// bytes in 1 blocks`.

use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    m.insert(String::from("k"), String::from("v"));
    println!("{}", m.len());
}
