// kind = "refuse"
// code = "BUSTY002"
// phrase = "an array length that is not an integer literal, an associated constant or a constant expression"
// stdout = "4\n"
// exit = 0
//
// `cfg!()` folded directly in a *type's* array length: rustc expands the
// invocation to `false` and the field is `[u8; 4]`. `cfg!` folds in a body and in
// a constant's initialiser (the associated-constant form is
// `items/cfg_bang_const_in_array_length.rs`), but a length written in a type is
// read by the type parser, which has no `CfgSet` in hand — the next wall on zmij's
// `COMPRESS` constant, one step narrower than the case beside it.
// ---
struct Packed {
    digits: [u8; if cfg!(any()) { 0 } else { 4 }],
}

fn main() {
    let packed = Packed { digits: [1, 2, 3, 4] };
    println!("{}", packed.digits.len());
}
