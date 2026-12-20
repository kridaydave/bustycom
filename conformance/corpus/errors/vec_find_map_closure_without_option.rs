// kind = "error"
// code = "E0308"
//
// A `find_map` closure that answers a value where rustc's signature wants
// `Option<B>`: rustc's `FnMut(Self::Item) -> Option<B>` refuses it
// `E0308` "expected `Option<_>`, found `u32`", and this build answers the same
// code and the same message for the shape where nothing in the program names `B`.
//
// The sentence is this build's where the position wrote no `Option` to check
// against — `Option<_>` is rustc's own spelling for a `B` nothing settled, so a
// reader who wrote the value closure gets the code and the words rustc gives.
// Where the position *does* name the answer (`let r: Option<u32> = …`) the closure
// is checked against that type and the mismatch names it, which is rustc's other
// spelling of the same error.
//
// The positive half is `vec/vec_find_map.rs`: a closure that answers `Some` is the
// terminal's own shape, so a build that refused every `find_map` closure would
// refuse that case too, and the pair pins both directions.
// ---
fn main() {
    let v = vec![1u8, 2, 3];
    println!("{:?}", v.iter().find_map(|x| if *x == 2 { 9u32 } else { 0 }));
}
