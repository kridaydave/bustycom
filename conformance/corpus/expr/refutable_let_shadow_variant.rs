// kind = "error"
// code = "E0530"
//
// `mut` makes the head a binding outright, and a binding may not take a unit
// variant's name: rustc's `let bindings cannot shadow unit variants`. The same name
// without `mut` is `E0005` (a pattern), which is why the mutability decides the code.
// ---
fn main() {
    let a: Option<u8> = Some(7);
    let mut None = a;
    None = None;
    println!("{:?}", a);
}
