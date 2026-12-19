// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses with `mut` must be attached to each individual binding and no code; this build refuses the shape with BUSTY002 through the `syn` re-read, whose sentence is `expected identifier` (the mode has no name to follow, which is what rustc is naming when it tells the reader to attach it to a binding)"
// ---
//
// `mut` is a binding mode: it is written in front of the name a pattern binds, and
// `let mut (a, b) = (1, 2);` is a program rustc refuses — "`mut` must be attached
// to each individual binding" — rather than a modifier it drops. This build used to
// drop it: the program compiled, the two bindings were not mutable, and nothing
// said so. A wrong-direction acceptance with no diagnostic is the shape no lane
// catches, so the fast pattern parser now reads the mode before it takes it and
// refuses when the pattern behind it is not a name.
//
// The shapes this keeps refusing are the ones rustc refuses in every position: a
// tuple or slice or literal pattern (`let mut [a, b]`), a struct or tuple-struct or
// path pattern (`let mut S { x }`, `let mut Some(x)`), a wildcard (`let mut _`), and
// `ref` written in front of any of them. A name, `ref mut x` and `mut x @ P` still
// take the mode, and `let (mut a, b)` writes it where rustc allows it.
fn main() {
    let mut (a, b) = (1, 2);
    println!("{} {}", a, b);
}
