// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// A `macro_rules!` an included file defines is in scope from the splice onward,
// so the call below resolves — `include!` expands as a textual splice and not as
// a module, which is the difference between this and `#[macro_use] mod`.
// ---
include!("macros.rs");

fn main() {
    println!("{}", twice!(21));
}
