// kind = "pass"
// stdout = ""
// exit = 0
//
// A name inside the `alloc` crate that this build does not declare is refused at the
// import, and the sentence names the crate the way the program spelled it: `alloc`.
// It used to name the module the driver keeps the crate under —
// `__busty_alloc_crate` — at a program that never wrote that name, which reads as an
// internal symbol rather than as a surface the build owes.
//
// `alloc::string` is the module that exists in every build (it carries `ToString`), so
// this sentence is the same on both sides of any change to the crate's other modules;
// `FromUtf8Error` is the item inside it that is not built.
//
// Promoted 2026-12-14 (BUST-349): `alloc::string::FromUtf8Error` is a declaration in
// the floor now — the failure `String::from_utf8` answers with — so the import above
// resolves and this program runs, prints nothing and exits 0 under both compilers.
// The sentence the case was written for is still the shape of the input: the crate
// spells the item `alloc::string::…` and this build answers it.
// ---
extern crate alloc;

use alloc::string::FromUtf8Error;

fn main() {
    let refused: Option<FromUtf8Error> = None;
    if refused.is_some() {
        println!("unreachable");
    }
}
