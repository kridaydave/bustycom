// kind = "error"
// code = "E0790"
//
// The name is used after the binding, and the use belongs to the *next* binding, not
// to this one: `let values = 5u8;` shadows it, so the deferred `Default::default()`
// is never settled and is refused at its own line.
//
// This is the shape a rule written over *names* gets wrong — "resolve the binding
// from any later read of `values`" compiles this program by settling the unannotated
// binding on the `u8` the shadowing one holds. The variable is what the use has to
// reach, and a shadowing binding is a different variable, exactly as rustc has it —
// which is why the refusal is rustc's `E0790` and not a mismatch between two names.
// ---
fn main() {
    let mut values = Default::default();
    let values = 5u8;
    println!("{}", values);
}
