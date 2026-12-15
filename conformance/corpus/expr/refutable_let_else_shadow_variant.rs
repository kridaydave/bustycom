// kind = "error"
// code = "E0530"
//
// `let … else` is where a refutable pattern is legal, and that is exactly why a
// reader writes a constructor's name there: a `Some` head with an `else` clause
// looks like it narrows. It does not — a binding may not take a tuple variant's
// name, with or without an `else` clause — so rustc's `E0530` is the answer. The
// head was never asked about constructors at all, so this compiled and ran.
// ---
fn main() {
    let r: Result<u8, u8> = Ok(1);
    let Some = r else { return; };
    println!("done");
}
