// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
// phrase = "`alloc::string` ships as a module and `FromUtf8Error` is not built in it yet"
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
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it, which is what a `refuse` case records.
// ---
extern crate alloc;

use alloc::string::FromUtf8Error;

fn main() {
    let refused: Option<FromUtf8Error> = None;
    if refused.is_some() {
        println!("unreachable");
    }
}
