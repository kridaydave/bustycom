// The value-path work beside the path-call refusal: an associated function read as
// a value (`let new = String::new;`, `String::as_str` at a `fn` pointer), and a
// path call whose receiver is written as the reference the method declares. The
// rule `refusals/path_call_receiver_not_a_reference.rs` needs must not refuse a
// first argument that already has the receiver's shape, and this program is what
// says so.
fn main() {
    let new = String::new;
    let empty = new();
    let s = String::from("hi");
    let as_str: fn(&String) -> &str = String::as_str;
    println!("{} {} {} {}", empty.len(), as_str(&s), s.as_str().len(), String::as_str(&s).len());
}
