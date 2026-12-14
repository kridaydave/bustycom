// kind = "pass"
// stdout = "a\nmade\n2\n2\n"
// exit = 0
//
// A payload that owns a buffer moves into the answer with the binding's value:
// `Some(String)` kept through `or_else` prints its text, the closure's
// `Some(String)` is the answer on the empty branch, and a `Vec` payload keeps its
// length. Nothing is copied out of the payload — the branch that wins hands over
// the words it already holds — so this is also the row that would double-free if
// the option were still treated as borrowed.
// ---
fn main() {
    let s: Option<String> = Some(String::from("a"));
    let r = s.or_else(|| None);
    println!("{}", r.unwrap());
    let n: Option<String> = None;
    let m = n.or_else(|| Some(String::from("made")));
    println!("{}", m.unwrap());
    let v: Option<Vec<u8>> = Some(vec![7, 8]);
    let w = v.or_else(|| Some(vec![1]));
    println!("{}", w.unwrap().len());
    let z: Option<String> = Some(String::from("zz"));
    let q = z.or_else(|| Some(String::from("yy")));
    println!("{}", q.unwrap().len());
}
