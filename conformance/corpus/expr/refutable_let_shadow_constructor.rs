// kind = "error"
// code = "E0530"
//
// `Some` is the built-in tuple variant's constructor, and a `let` binding may not
// take its name: rustc's `let bindings cannot shadow tuple variants`, with no `mut`
// needed. Read as a binding the statement moved the result into a local called
// `Some` and left the program running.
// ---
fn main() {
    let r: Result<u8, u8> = Ok(1);
    let Some = r;
    println!("{:?}", r);
}
