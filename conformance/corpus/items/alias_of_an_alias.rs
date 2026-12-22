// kind = "pass"
// stdout = "1\n1\n"
// exit = 0
// ---
// A chain of aliases ends at one type: `Top` names `Mid` names `Base` names
// `Vec<u8>`, so `Top::new()` is the vector's constructor and a `Base` accepts a
// `Top` with no conversion. Walking one link and stopping would leave the last
// alias's def in hand, which declares no associated item at all.
type Base = Vec<u8>;
type Mid = Base;
type Top = Mid;

fn main() {
    let mut v: Top = Top::new();
    v.push(7);
    let b: Base = v;
    println!("{}", b.len());
    let again: Mid = Mid::new();
    println!("{}", again.len() + 1);
}
