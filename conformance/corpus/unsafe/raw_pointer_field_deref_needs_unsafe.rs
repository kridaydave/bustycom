// kind = "error"
// code = "E0133"
// ---
// A field of a raw pointer's pointee is read through an `unsafe` block, exactly
// as the whole pointee is: the borrow names bytes the type system has no claim on.
struct Slot {
    text: String,
}

fn main() {
    let s = Slot { text: String::from("hi") };
    let p: *const Slot = &s;
    let q = &(*p).text;
    println!("{}", q.len());
}
