// kind = "error"
// code = "E0599"
//
// `String` is a built-in type this build models without a def, so a path over it
// has no type to resolve through. A miss used to be walked as modules and reported
// against the type itself — `E0433 could not find `String` in `the crate root``,
// which blames a name that plainly exists. The miss is now the type's own, which is
// the code rustc answers with for the same program.
// ---
fn main() {
    String::bogus(1);
}
