// kind = "pass"
// stdout = "x 1\nb 2\n"
// exit = 0
//
// A box that was moved out of and then assigned again: the binding held nothing
// between the two, so the assignment frees the new allocation once and the old
// one belongs to the binding the value moved into. Freeing the moved-out place
// instead is a double free, and it aborts.
// ---
fn main() {
    let b = Box::new(1i64);
    let x = *b;
    let mut b = b;
    b = Box::new(2i64);
    println!("x {}", x);
    println!("b {}", *b);
}
