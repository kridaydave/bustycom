// kind = "pass"
// stdout = "3\nempty\n"
// exit = 0
//
// A `Box<T>` payload in an enum whose payload is the parameter. The variant holds one
// address whatever `T` is, and the tag is the enum's own word: the instantiations here
// differ (`i64` and `u16`), so a payload read at the template's width would print the
// neighbouring bytes of the payload or of the next value in the frame.
//
// The empty variant is the control that makes the payload read mean something: a
// layout that answered the same for both instantiations would still have to keep
// `Slot::Empty` distinguishable, and the second line proves it does.
// ---
enum Slot<T> {
    Full(Box<T>),
    Empty,
}

fn main() {
    let a = Slot::Full(Box::new(3i64));
    let b: Slot<u16> = Slot::Empty;
    match a {
        Slot::Full(x) => println!("{}", *x),
        Slot::Empty => println!("empty"),
    }
    match b {
        Slot::Full(x) => println!("{}", *x),
        Slot::Empty => println!("empty"),
    }
}
