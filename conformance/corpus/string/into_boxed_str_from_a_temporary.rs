// kind = "pass"
// stdout = "from a temporary\n"
// exit = 0
//
// `String::from("…").into_boxed_str()` — the receiver is a temporary, not a
// binding (`serde_json`'s `raw.rs:207` `json.into_boxed_str()` reaches the same
// shape through an owned field). The temporary is bound to a slot so its buffer
// has a place to move out of, rather than being refused or copied.
// ---
fn main() {
    let boxed = String::from("from a temporary").into_boxed_str();
    println!("{}", boxed);
}
