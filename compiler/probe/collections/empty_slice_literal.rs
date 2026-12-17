// A zero-length array literal with its type on the binding: `let empty: &[u8] = &[];`.
// rustc infers the element from the annotation and prints `0 / true / 0 / []`.
//
// This build refuses it, even though the annotation is right there:
//
//   BUSTY002: an empty array literal `[]` (its element type cannot be inferred here)
//   is not implemented in this build
//
// A zero-length literal is the plainest thing in a crate's tests, and the annotation is
// exactly the place rustc reads the element from, so the refusal is a drop-in gap rather
// than a nicety. The green neighbours stay in the program so a half-fix shows: an empty
// `Vec`'s view, an empty `&str`, and a non-empty annotated slice literal all work today.
fn main() {
    let empty: &[u8] = &[];
    println!("{}", empty.len());
    println!("{}", empty.is_empty());
    println!("{:?}", empty.iter().count());

    let owned: Vec<u8> = Vec::new();
    let view = owned.as_slice();
    println!("{}", view.len());

    let text: &str = "";
    println!("{}", text.len());

    let one: &[u8] = &[7];
    println!("{:?}", one);
}
