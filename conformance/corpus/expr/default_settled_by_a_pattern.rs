// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// TLDR: a literal pattern settles a scrutinee whose type is still open. A `match` whose
// first arm is `1u8`, read against `let x = Default::default();`, names `x` as `u8`:
// rustc builds it, takes the `_` arm and prints `0`, and so does this build.
//
// The pattern is a type position: it writes the type it matches, so it is the same
// question an annotation asks. A deferred binding read as a scrutinee was refused
// `E0308 mismatched types: expected {generic}, found integer` — blaming the pattern for
// a type the program never wrote, on a program rustc accepts. The refusal case beside
// this one pins the other half: a scrutinee read only by `_` names nothing and still
// refuses.
// ---
fn main() {
    let x = Default::default();
    let n = match x {
        1u8 => 1,
        _ => 0,
    };
    println!("{}", n);
}
