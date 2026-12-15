// kind = "pass"
// stdout = "hi\nhello\n"
// exit = 0
//
// `ToOwned::clone_into` is rustc's provided method: it *replaces* what the target
// held with the owned copy, rather than appending to it. The `str` impl and the
// `String` impl answer it here, which is what the `ToOwned` row in
// `shipped/borrow.rs` has claimed since the tables were split.
// ---
use std::borrow::ToOwned;

fn main() {
    let mut t = String::from("xx");
    "hi".clone_into(&mut t);
    println!("{}", t);
    let mut u = String::new();
    String::from("hello").clone_into(&mut u);
    println!("{}", u);
}
