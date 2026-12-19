// kind = "pass"
// stdout = "4\nnone\n"
// exit = 0
//
// TLDR: `let Some(d): Option<i64> = Some(4) else { return };` is a refutable
// pattern made legal by its `else`, and the annotation is written after the
// pattern the same way it is after a name. rustc runs it; this build refused it
// with `BUSTY002` until the front end stopped reading an annotated pattern as a
// construct it did not have.
//
// `else` was a second door and it is now open on both paths: the `Some` head takes
// the type, the pattern is checked against `Option<i64>` rather than against
// whatever the initialiser happened to be, and the second statement's `None`
// reaches the clause and prints. An `else` clause is still what makes a refutable
// head legal — without it the same program is `E0005`, which
// `errors/annotated_pattern_refutable.rs` pins.
// ---
fn main() {
    let Some(d): Option<i64> = Some(4) else { return };
    println!("{}", d);
    let empty: Option<i64> = None;
    let Some(e): Option<i64> = empty else {
        println!("none");
        return;
    };
    println!("{}", e);
}
