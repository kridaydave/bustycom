// kind = "error"
// code = "E0277"
// rustc_codes = ["E0369"]
//
// The negative half of `string/utf8_error_surface.rs`: `Utf8Error` is `Clone`,
// `Copy`, `PartialEq` and `Eq` in rustc and is nothing else — there is no
// `PartialOrd`, so `<` on two of them is E0369. The rows that case needs are
// four impls of the derive set, and the defect this case exists to catch is an
// arm keyed on the type's name rather than on the trait: a build that answered
// the family by name would be free to answer ordering too, and a program that
// compiles a comparison rustc refuses is this build claiming a total order over
// two offsets that the standard library never promises.
//
// rustc says E0369 here and this build says E0277 — the code is the difference
// between them, not the refusal: both name `PartialOrd` as the missing trait,
// and neither compiles it.
// ---
fn main() {
    let a = std::str::from_utf8(&[0xffu8]).unwrap_err();
    let b = std::str::from_utf8(&[0xfeu8]).unwrap_err();
    if a < b {
        println!("less");
    }
}
