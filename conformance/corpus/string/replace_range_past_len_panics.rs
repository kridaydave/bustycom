// kind = "pass"
// stdout = "before 5\n"
// exit = 101
//
// An end past the length: rustc's `slice::range` refuses it before either
// boundary assertion is reached, with a message naming the index it met and
// the length, so the program ends with `range end index 10 out of range for
// slice of length 5`. The order matters: a build that asked the boundary
// question first would print a message rustc never prints.
// ---
fn main() {
    let mut s = String::from("hello");
    println!("before {}", s.len());
    s.replace_range(3..10, "x");
    println!("after [{}]", s);
}
