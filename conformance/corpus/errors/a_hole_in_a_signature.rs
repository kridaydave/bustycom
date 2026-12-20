// kind = "error"
// code = "E0121"
//
// A hole in an **item header** is still refused, and it is refused as rustc
// refuses it: `_` asks to be inferred from a body, and an item's type is what
// everything that uses the item is checked against, so there is no body here to
// answer it. rustc's sentence names the kind of signature the hole sits in.
//
// The code is the point of this case. Before the annotation positions learned to
// infer (`expr/a_hole_in_a_let_annotation.rs`), every written `_` outside a
// turbofish was `E0425 cannot find type `_` in this scope` — a code that says the
// name is unbound, which sends a reader looking for a `use` that does not exist.
// A signature hole is now `E0121`, and the *body* positions that used to answer
// the same code infer instead. Both halves of that split are pinned.
// ---
fn make() -> _ {
    1u8
}

fn main() {
    let _ = make();
}
