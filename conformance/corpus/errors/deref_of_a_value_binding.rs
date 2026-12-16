// kind = "error"
// code = "E0614"
//
// ---
// The other direction of `pattern/ref_scrutinee_binding_mode.rs`: the same
// `Some(v)` matched against an *owned* option binds the `i32` itself, so the `*v`
// that reads through a binding over a `&opt` is a dereference of a number here —
// rustc's `E0614`, and this build's. Binding by reference over a reference is the
// rule; it does not make `*` legal on a value.
fn main() {
    let opt: Option<i32> = Some(5);
    match opt {
        Some(v) => println!("{}", *v),
        None => {}
    }
}
