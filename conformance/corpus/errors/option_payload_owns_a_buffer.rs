// kind = "refuse"
// code = "BUSTY002"
// stdout = "true Some((\"hello\", 1))\n"
// exit = 0
//
// An `Option` whose payload owns a buffer does not compare here, and it must stay
// that way: reading the payload out of the option is a copy, and a copy of a tuple
// holding a `String` is a second owner of that buffer. Answering this program
// compiled it and then printed `Some(("after", 1))` out of freed memory before
// aborting with `free(): double free detected in tcache 2`.
//
// The gate asks whether a *copy* of the payload would be a second owner, which is a
// walk over what the payload contains — a tuple or a struct owning through its
// fields included — not whether the payload's own variant is one of the owning
// shapes.
// ---
fn main() {
    let x = Some((String::from("hello"), 1u8));
    let y = Some((String::from("hello"), 1u8));
    let same = x == y;
    println!("{} {:?}", same, x);
}
