// kind = "error"
// code = "E0271"
// notes = "rustc resolves the `?` residual's error type and refuses with E0271 (it names the payload's projected error against the body's); this build emits the same code and this build's own sentence."
//
// A `?` whose body returns a box of an object trait the surface has no `From`
// impl for, with the operand's payload still an inference variable:
// `let n: i64 = "42".parse()?` inside a `Result<(), Box<dyn Debug>>` body.
//
// Two things make this the E0271 shape rather than the E0277 one, and both are
// rustc's:
//
//   * the payload `F` of `str::parse` is not named, so the error type is still
//     the projection `<F as FromStr>::Err` when the `?` residual is checked —
//     with the turbofish (`"42".parse::<i64>()`) the projection resolves and
//     rustc reports the missing conversion (E0277) instead; and
//   * the body returns a trait object no `From` impl in the surface is written
//     for, so there is no candidate impl to name a failed bound on. `Box<dyn
//     Error>` has the floor's blanket `From<E>` rows, which is why a type that is
//     no `Error` into that box is the E0277 shape (`qmark_mismatched_error_box.rs`
//     pins the boxed-`Debug` half reached by a declared error type).
//
// This build types `parse`'s error concretely, so the open payload is the
// standing evidence that rustc never resolved that projection; the code follows
// rustc's and the sentence stays this build's.
// ---
use std::fmt::Debug;

fn width(text: &str) -> Result<i64, Box<dyn Debug>> {
    let n: i64 = text.parse()?;
    Ok(n)
}

fn main() {
    match width("42") {
        Ok(n) => println!("{}", n),
        Err(e) => println!("error {:?}", e),
    }
}
