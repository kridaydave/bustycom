// kind = "error"
// code = "E0277"
// ---
// A collection of the *value* asked of a chain that hands references: `iter()`
// over a `Vec<i64>` yields `&i64`, so `Vec<i64>: FromIterator<&i64>` does not hold
// and rustc refuses with E0277.
//
// The refusal is the point. A chain that answered the value where rustc answers a
// reference compiles this program into a collection rustc never builds, which is a
// wrong answer that no diagnostic catches — the same defect the passing case
// `expr/iter_item_reference.rs` pins from the other side, where
// `Vec<&i64>` is the collection the chain does build.
fn main() {
    let v: Vec<i64> = vec![1, 2, 3];
    let c: Vec<i64> = v.iter().collect();
    println!("{:?}", c);
}
