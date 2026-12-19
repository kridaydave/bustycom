// kind = "error"
// code = "E0005"
// ---
//
// A written type does not make a refutable pattern irrefutable. `Some(d)` over an
// `Option<i64>` matches one variant, so a `let` without `else` is rustc's `E0005`
// — the annotation is the type the pattern is read *against*, not a promise the
// pattern covers it.
//
// Before the annotation was read at all this program was `BUSTY002`, so the
// refutability was never the question. `pattern/annotated_pattern_let_else.rs` is
// the same head with the `else` that makes it legal.
fn main() {
    let Some(d): Option<i64> = Some(4);
    println!("{}", d);
}
