// kind = "pass"
// stdout = "false true\n"
// exit = 0
//
// A `String` subject: `impl PartialEq for String` is the byte comparison, and this
// build writes no row for it either. The operator spelling `a == b` answered it and
// the qualified spelling refused, which is the same wall as a scalar's.
// ---
fn main() {
    let a = String::from("a");
    let b = String::from("b");
    println!("{} {}", PartialEq::eq(&a, &b), PartialEq::eq(&a, &a));
}
