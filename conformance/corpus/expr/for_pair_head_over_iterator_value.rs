// kind = "pass"
// stdout = "0 a\n1 \u00e9\n3 \u20ac\n2\n"
// exit = 0
//
// `for (i, c) in it` where `it` is a value, not a call: the head is a pattern, so
// rustc binds the iterator's item to one name and takes it apart where the walk
// hands it over — the same `match` arm a `for` over a name is. This build answered
// the shape only for the iterables whose pair it could build itself (a
// `char_indices()` call in place, a sequence of pairs, a map) and refused every
// other one with `a `for` loop over a pair in `CharIndices``, which is the wall
// `proc-macro2`'s `ident_not_raw` stands on.
//
// The first scalar is taken **before** the loop, so the loop walks a cursor that
// has already moved: a fix that re-read the text from its start would print `0 a`
// twice and `2` for `€`. The index is the byte offset, so `é` is two bytes and
// `€` begins at 3.
// ---
fn main() {
    let text = String::from("aé€");
    let mut it = text.char_indices();
    match it.next() {
        Some((i, c)) => println!("{} {}", i, c),
        None => println!("none"),
    }
    let mut seen = 0;
    for (i, c) in it {
        println!("{} {}", i, c);
        seen = seen + 1;
    }
    println!("{}", seen);
}
