// A zero-length array literal with its type on the binding: `let empty: &[u8] = &[];`.
// rustc infers the element from the annotation and prints `0 / true / 0 / 0 / 0 / [7]`.
//
// This build refused it until #1220, with `BUSTY002: an empty array literal `[]` (its
// element type cannot be inferred here)`, though the annotation is right there. The
// program stays as the pin for the accepted shape — the literal is the plainest thing in
// a crate's tests, and the element is the position's — beside the green neighbours a
// half-fix would leave standing: an empty `Vec`'s view, an empty `&str`, and a non-empty
// annotated slice literal.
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
