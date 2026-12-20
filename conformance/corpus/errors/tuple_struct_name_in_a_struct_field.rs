// kind = "error"
// code = "E0530"
// ---
//
// The same name one position over, in a struct field, where the classifier
// already refused it: kept as its own case so the field cannot lose the refusal
// while the payload gains it. A field and a payload are two different walks
// through this file, and a change to one has twice taken the other with it.
struct Q(u8);

struct S {
    q: Q,
}

fn main() {
    let s = S { q: Q(1) };
    match s {
        S { q: Q } => println!("one"),
        _ => println!("no"),
    }
}
