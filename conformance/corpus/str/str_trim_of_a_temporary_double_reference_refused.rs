// kind = "refuse"
// code = "BUSTY002"
// stdout = "'hi'\n"
// exit = 0
//
// A `&&str` that is not held in a place: `words.first().unwrap()` is the one-word
// pointer itself, and `trim` would have to read the two words of the `&str` it
// points at — through a slot the statement does not own. rustc hands the
// dereference's value straight on; this build would have to invent the place,
// so the shape is refused by name at the call.
//
// Before this refusal existed the same program compiled the checker and died in
// the backend: `BUSTY001 code generation for def 461 is not possible in this
// build (backend: native): `trim` on a `&&str``. A named refusal beats an
// internal error, and the place-held form of the same receiver is a row of its
// own in `str_text_through_a_double_reference.rs`.
//
// The `stdout` and `exit` lines are what rustc does with this program.
// ---
fn main() {
    let words: Vec<&str> = vec!["  hi  "];
    println!("'{}'", words.first().unwrap().trim());
}
