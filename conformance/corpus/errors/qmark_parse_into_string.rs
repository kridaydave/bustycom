// kind = "error"
// code = "E0277"
//
// The other unchanged shape: the body's error is not a type an impl is written
// for at all, and it is not a trait object either — `String` has no `From` row
// for the parse error, so the conversion the operator asks for does not exist.
// rustc's code is E0277 here and its sentence names the target; this build's
// sentence names both types, under the same code.
//
// The `?` is the same expression as the E0271 row's (`errors/
// qmark_residual_equality_box_dyn_debug.rs`), from the same open payload. Only
// the body's error type differs, which is what makes this row the evidence that
// the split is about the target and not about `parse`.
// ---
fn width(text: &str) -> Result<i64, String> {
    let n: i64 = text.parse()?;
    Ok(n)
}

fn main() {
    match width("42") {
        Ok(n) => println!("{}", n),
        Err(e) => println!("error {}", e),
    }
}
