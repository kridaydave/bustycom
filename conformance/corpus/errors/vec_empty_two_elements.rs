// kind = "error"
// code = "E0308"
// ---
//
// One element, named twice differently. `v.push(1u8)` settles the empty vector's
// element on `u8`, and `v.push(2u16)` then meets a `Vec<u16>`-shaped use of a
// `Vec<u8>`: rustc's `E0308`, at the second `push`.
//
// The failure this guards is an element that is re-read from each use rather than
// settled once — a rule that let the later `u16` win would compile this program,
// and it prints a different type's bytes from the one rustc builds. The positive
// half is `vec/vec_empty_from_later_use.rs`.
// ---
fn main() {
    let mut v = vec![];
    v.push(1u8);
    v.push(2u16);
    println!("{:?}", v);
}
