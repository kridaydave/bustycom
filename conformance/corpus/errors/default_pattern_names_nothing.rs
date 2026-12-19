// kind = "error"
// code = "E0790"
//
// A pattern that writes no type names nothing: `match x { _ => … }` reads the binding
// without saying what it is, so `Default::default()` has no impl to call. rustc refuses
// `E0790` at the call and so does this build.
//
// The pair to `expr/default_settled_by_a_pattern`: a literal pattern writes the type it
// matches and is therefore a name, while a wildcard is a read of the scrutinee and
// nothing more. Reading any pattern as a settlement compiles this program.
// ---
fn main() {
    let x = Default::default();
    match x {
        _ => println!("any"),
    }
}
