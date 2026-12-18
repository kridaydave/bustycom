// kind = "error"
// code = "E0133"
//
// A dependency's `pub unsafe fn` is unsafe in the dependent. The image carried no
// unsafety field, so the reader registered every import as `unsafety: false` and
// wrote a def row with no `UNSAFE` bit — the check that asks for a block read a
// bit nothing set, and a call rustc refuses compiled here. This case is the
// dependent's side of that: the call is refused with rustc's code.
// ---
fn main() {
    println!("{}", helper::poke());
}
