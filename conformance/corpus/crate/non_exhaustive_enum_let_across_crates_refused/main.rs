// kind = "error"
// code = "E0005"
//
// A `let` binds only an irrefutable pattern, and a variant pattern of a
// `#[non_exhaustive]` enum is refutable however many variants the image lists: the
// declaring crate may add one. rustc answers `E0005` — "refutable pattern in local
// binding" — with a help that names the `_` the pattern needs.
//
// The three refusals of this property are one question asked at three surfaces: a
// literal (`E0639`), a pattern (`E0638`), and a binding (`E0005` here). A type whose
// variants cover the declaration today covered the binding here, so the program
// compiled and ran.
// ---
fn main() {
    let s = helper::Shape::Round;
    let helper::Shape::Round = s;
    println!("1");
}
