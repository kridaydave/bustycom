// kind = "pass"
// stdout = "Some(\"hi\")\nSome(\"hi\")\nNone\nSome(3)\nSome(\"hi\") None\n"
// exit = 0
//
// A `&Option<T>` prints the option and leaves it whole, for the payload that owns
// a buffer and for the one that does not: the borrow is read where it lives, so
// the statement does not release the `String` the binding still owns. Without it
// the line printed and the program aborted with `free(): double free detected in
// tcache 2`. **A printer borrows, and a deref of a borrow is the borrow's place.**
// ---
fn show(o: &Option<String>) {
    println!("{:?}", o);
}

fn main() {
    let o: Option<String> = Some(String::from("hi"));
    println!("{:?}", &o);
    show(&o);
    let none: Option<String> = None;
    println!("{:?}", &none);
    let small: Option<u8> = Some(3);
    println!("{:?}", &small);
    println!("{:?} {:?}", o, none);
}
