// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// A chain whose `map` borrows from the element: rustc hands the closure a
// `&String`, so `s.as_str()` is a `&str` into the vector's own buffer and the chain
// counts two items. This build hands the closure the same `&String` — the item of a
// chain over a borrowed sequence is the reference (`expr/iter_item_reference.rs`) —
// so the borrow names the vector's own buffer and nothing is copied. The file's name
// is historical: it pinned the refusal a value item forced, and the reference item
// outgrew it.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("ab"), String::from("cde")];
    println!("{}", v.iter().map(|s| s.as_str()).count());
}
