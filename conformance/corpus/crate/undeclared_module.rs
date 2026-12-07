// kind = "error"
// code = "E0433"
//
// A path whose first segment is neither a module of this scope nor a type: `E0433`,
// which is what rustc reports for a path in expression position.
// ---
fn main() {
    nope::f();
}
