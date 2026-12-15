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
// The `stdout` and `exit` lines are what rustc does with this program.
//
// Promoted 15 Dec: `alloc::string::FromUtf8Error` is a declaration in the floor now —
// always spliced, because the *type* has to answer the import, with the one method
// that names `std::str::Utf8Error` beside the text surface that carries it — so this
// program resolves, runs and prints nothing under both compilers.
// ---
extern crate alloc;

use alloc::string::FromUtf8Error;

fn main() {
    let refused: Option<FromUtf8Error> = None;
    if refused.is_some() {
        println!("unreachable");
    }
}
