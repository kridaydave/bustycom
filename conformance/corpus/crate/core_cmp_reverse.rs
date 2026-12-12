// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// `core::cmp::Reverse` is an item this build has not built, in a module it does
// ship. The answer names the item rather than reporting an unresolved import: a
// name inside a shipped module is a surface the compiler owes, not a name the
// crate mistyped. (Before the floor covered the prelude's own modules, this was
// `E0432 unresolved import`. Another thread builds the item.)
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it, which is what a `refuse` case records.
// ---
use core::cmp::Reverse;

fn main() {
    let wrapped = Reverse(1i32);
    println!("{}", wrapped.0);
}
