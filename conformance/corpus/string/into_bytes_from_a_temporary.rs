// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// `String::from("temp").into_bytes()` — the receiver is a temporary, bound to a
// slot so its header has a place to move from rather than being copied.
// ---
fn main() {
    let v = String::from("temp").into_bytes();
    println!("{}", v.len());
}
