// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// `cfg!()` folded in a *type's* array length: rustc expands the invocation to
// `false` and the field is `[u8; 4]`. `cfg!` folded in a body and in a constant's
// initialiser (the associated-constant form is
// `items/cfg_bang_const_in_array_length.rs`), but a length written in a type is
// read by the type reader, which had no `CfgSet` in hand — the next wall on
// zmij's `COMPRESS` constant, one step narrower than the case beside it. The row
// was written as a `BUSTY002` refusal while that was so; the fold it waited for is
// what promoted it, with the program and the value unchanged, and its true-arm
// companion is `items/cfg_bang_field_array_len_true.rs`.
//
// The predicate is `any()`, which is false on every host, and the `else` arm is
// the one that does not fit the four-element initialiser: a build that folded the
// invocation to `true` would ask for a zero-length array and refuse the literal.
// ---
struct Packed {
    digits: [u8; if cfg!(any()) { 0 } else { 4 }],
}

fn main() {
    let packed = Packed { digits: [1, 2, 3, 4] };
    println!("{}", packed.digits.len());
}
