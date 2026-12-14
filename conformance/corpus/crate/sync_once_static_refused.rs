// kind = "refuse"
// code = "BUSTY002"
// phrase = "constant expression required"
// stdout = "init\n"
// exit = 0
//
// The one shape proc-macro2 asks for, a `Once` in a `static` initialised by
// `Once::new()`. `Once` resolves — the name is built, and `sync_once_call.rs`
// beside this case runs one — and what refuses is the `static`: an initialiser
// that is a call is "constant expression required", because a static here is
// materialised per body from its initialiser rather than given one address. So the
// wall is storage for a `static`, not the name, and a program that never writes the
// static form compiles.
// rustc compiles this program and prints `init` (stdout/exit above); bustc stops at
// the initialiser.
// ---
use std::sync::Once;

static INIT: Once = Once::new();

fn initialize() {
    println!("init");
}

fn main() {
    INIT.call_once(initialize);
}
