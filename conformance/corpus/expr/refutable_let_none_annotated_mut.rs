// kind = "error"
// code = "E0530"
//
// `mut` makes the head a binding outright, and the annotation does not change that:
// a binding may not take a unit variant's name with or without a written type, so
// rustc's `let bindings cannot shadow unit variants` is the same answer here as for
// the `mut` spelling written without a type. A written type is only the type the
// head is read against.
// ---
fn main() {
    let a: Option<u8> = Some(7);
    let mut None: Option<u8> = a;
    None = None;
    println!("{:?}", a);
}
