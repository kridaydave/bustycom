// kind = "pass"
// stdout = "5\n"
// exit = 0
// ---
// The `Some(ref x)` shape keeps the name it was refused under: `BUSTY002`, "a
// `ref` binding of a `Some` payload", refused while an owned option's payload
// could only be reached through a copy of the option.
//
// A written `ref` asks the scrutinee the same question a `ref mut` does — does it
// have a place a borrow may name — and the payload of an `Option` in a place is
// such a place, so the binding is the payload's own address and the arm reads it.
// Refused by name while the `Some(x)` arm beside it binds by value.

fn main() {
    let o: Option<u8> = Some(5);
    match o {
        Some(ref x) => println!("{}", *x),
        None => println!("none"),
    }
}
