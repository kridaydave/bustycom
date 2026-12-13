// kind = "pass"
// stdout = "(\"z\", 9)\n(\"z\", 9)\n((\"a\", 1), 5)\n\"hi\"\n(\"z\", 9) ((\"a\", 1), 5)\n"
// exit = 0
//
// A `&(String, i32)` prints the tuple and leaves it whole, and the nested tuple
// needs the walk to recurse through the borrow as well as the field: a member
// holding a buffer is read out of the place the borrow names, never out of a copy
// the statement would release. Without it the line printed and the program
// aborted with `free(): double free detected in tcache 2`. **A printer borrows,
// and a deref of a borrow is the borrow's place.**
// ---
fn show(t: &(String, i32)) {
    println!("{:?}", t);
}

fn main() {
    let t = ("z".to_string(), 9);
    println!("{:?}", &t);
    show(&t);
    let nested = (("a".to_string(), 1), 5);
    println!("{:?}", &nested);
    let s = String::from("hi");
    println!("{:?}", &s);
    println!("{:?} {:?}", t, nested);
}
