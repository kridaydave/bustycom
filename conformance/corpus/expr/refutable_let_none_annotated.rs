// kind = "error"
// code = "E0005"
//
// The annotated spelling of a `let` head naming `None`. The written type is the type
// the head is read against, not a licence to bind: `None: Option<u8>` is still the
// prelude's unit variant and still does not cover `Some`, so rustc refuses it with
// `E0005`. Read as a binding it compiled and ran with the pattern unchecked, which
// made `let x: T …` — the commonest `let` spelling — the family's widest hole.
// ---
fn main() {
    let a: Option<u8> = Some(7);
    let None: Option<u8> = a;
    println!("{:?}", a);
}
