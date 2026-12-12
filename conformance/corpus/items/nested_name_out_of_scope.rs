// kind = "error"
// code = "E0425"
//
// A nested item's name belongs to the block that declares it: `outsider` cannot
// call `hidden`, and rustc says `E0425`. Hoisting the definition to the module
// unrenamed made the name crate-visible, so this crate compiled and printed —
// a name rustc does not have resolving as though it did.
// ---
fn main() {
    fn hidden() -> i64 {
        7
    }
    println!("{}", hidden());
}

fn outsider() -> i64 {
    hidden()
}
