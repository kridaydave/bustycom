// kind = "pass"
// stdout = "3\nabc\n"
// exit = 0
//
// The same rule for `char_indices()`: one read of the receiver is a question
// about its type, not a use of the value, so the binding is still whole after
// the iterator is made.
// ---
fn main() {
    let s = String::from("abc");
    let indices = s.char_indices();
    println!("{}", s.len());
    println!("{}", s);
    let _ = indices;
}
