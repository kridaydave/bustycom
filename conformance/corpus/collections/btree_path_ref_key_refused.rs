// kind = "refuse"
// code = "BUSTY002"
// phrase = "rustc's path order is by component"
// stdout = "\"a/x\":2 \"b/x\":1 \nSome(1) 2\n"
// exit = 0
//
// `BTreeMap<&PathBuf, _>`, the shape the text key's reference was lifted for and
// this one is not. rustc accepts it (`impl Ord for Path` is by component), and
// this build keeps refusing it by name — the sentence says which order it waits
// on, a path's own — for the reason the reference rule does not reach it.
//
// A path's order is not its text's. Component order makes `a//b` compare equal to
// `a/b` and puts a separator nowhere a byte walk would, so a text order read
// through the pointer would be a table sorted wrongly rather than a key the
// table cannot sort — a wrong answer, not a missing one. And there is no order to
// read through in the first place: this build's `Path`/`PathBuf` carry
// `PartialEq`/`Eq` only, so `<` on two of them is `E0277` here while it compiles
// under rustc.
//
// The surface it waits on is `Path`'s and `PathBuf`'s `Ord` — component order,
// with what it does to repeated separators and trailing ones — before a path key
// can join the table, by value or by reference.
//
// The stdout is what rustc prints for the day the refusal is lifted.
// ---
use std::collections::BTreeMap;
use std::path::PathBuf;

fn main() {
    let a = PathBuf::from("b/x");
    let b = PathBuf::from("a/x");
    let mut m: BTreeMap<&PathBuf, i64> = BTreeMap::new();
    m.insert(&a, 1);
    m.insert(&b, 2);
    for (k, v) in m.iter() {
        print!("{:?}:{} ", k, v);
    }
    println!("");
    println!("{:?} {}", m.get(&a), m.len());
}
