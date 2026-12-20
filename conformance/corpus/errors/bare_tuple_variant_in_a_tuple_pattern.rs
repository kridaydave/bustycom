// kind = "error"
// code = "E0530"
// ---
//
// A tuple variant a bare name reaches is not a binding either, and rustc refuses
// the bind outright: `E0530`, "match bindings cannot shadow tuple variants".
// Reading `Some` as an ordinary name made this an arm that matched every pair —
// a silent wrong value where rustc refuses the program — and reading it as a
// unit variant called `Some` would have said something untrue about the
// construct. `Some`, `Ok` and `Err` are the prelude's constructors: names every
// module has in scope and none binds, which is why the resolution table cannot
// answer for them.
fn main() {
    let a: Option<u8> = Some(3);
    match (a, 1u8) {
        (Some, k) => println!("{}", k),
        _ => println!("no"),
    }
}
