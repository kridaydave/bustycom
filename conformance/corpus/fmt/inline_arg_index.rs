// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// An explicit argument index: rustc takes the argument by position and prints it.
// This build's placeholders are `{}`, `{:?}`, `{name}` and `{name:?}`, so the index
// is refused by name rather than read as a named argument.
// ---
fn main() {
    println!("{0}", 1);
}
