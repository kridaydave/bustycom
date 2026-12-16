// kind = "error"
// code = "E0277"
//
// `String: FromIterator<char>` takes scalars, so a chain whose items are numbers
// is `FromIterator`'s bound failing — rustc's E0277, and this build's own sentence
// names the collection and the item: "a value of type `String` cannot be built from
// an iterator over elements of type `i64`".
//
// The refusal is the point. A build that collected any item into text would print a
// string rustc never builds, which is a wrong answer no diagnostic catches — the
// same defect `iter_collect_value_refused.rs` pins from the vector side.
// ---
fn main() {
    let v = vec![97i64, 98, 99];
    let s: String = v.iter().copied().collect();
    println!("{}", s);
}
