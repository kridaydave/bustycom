// kind = "pass"
// stdout = "2 true\n"
// exit = 0
//
// TLDR: `BTreeMap::new()` with no annotation takes its key and its value from the
// first use that names them, and that use here is the `insert` — rustc's
// inference, and the way every map a program builds begins.
//
// A vector's element is an `ElemTy` with an open row and a table's arguments are
// plain `Ty`, so nothing unified them: the constructor demanded an annotation and
// refused the line every map starts with. The table now opens two arguments the
// way the vector opens its element, and the `insert` settles both.
//
// Nothing is settled at `new()` itself: the arguments stay open until something
// agrees with them, which is why `btree_new_never_settled` still refuses. That
// pair is the whole rule — the constructor guesses nothing, and the first use is
// what writes the type.
// ---
use std::collections::BTreeMap;

fn main() {
    let mut versions = BTreeMap::new();
    versions.insert("a", 1u32);
    versions.insert("b", 2u32);
    println!("{} {}", versions.len(), versions.contains_key("b"));
}
