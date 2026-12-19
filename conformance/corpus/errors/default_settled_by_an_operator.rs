// kind = "error"
// code = "E0283"
//
// An arithmetic operator does not name a binding's type, so `Default::default()`
// settled by nothing but `x + 1u8` is refused. rustc refuses it too (`E0790`, "cannot
// call associated function on trait without specifying the corresponding `impl`
// type"), and it refuses it even with the result annotated: `let y: u8 = x + 1u8;` is
// the same error there.
//
// This is the direction the deferral must never take. An operator reads its operands
// at a width and unifies them with each other; a position that *names* a type — an
// annotation, an argument, a return, a field's value, a pattern — is the only thing
// rustc lets settle the `Self` of a receiver-less associated function. Read as a
// settlement, the operator's unification compiles this program, prints `1`, and every
// argument the `+` makes about a type the program never wrote goes unchecked.
//
// The sentence is the one this build gives the call with nothing to settle it; the
// code is its table's for "no receiver type and no expected type".
// ---
fn main() {
    let x = Default::default();
    let y = x + 1u8;
    println!("{}", y);
}
