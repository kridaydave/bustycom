// kind = "refuse"
// code = "BUSTY002"
// phrase = "exports `Buffer::format`, which is a generic item whose side body file carries no body for it"
// stdout = ""
// exit = 0
//
// A public method that declares type parameters of its own is a name the dependency
// exports and this image cannot answer: since `BUSTYMETA21` the record carries the
// method's own parameter list, and what is missing is its **body** — a closure, a
// `read`, a second block is a statement this format does not spell, and a row
// published without a body would let the call resolve and fail at the instantiation,
// which names the wrong layer. So the call is refused **by name**, with the reason
// the body writer gave, the way a `withheld` record answers a path.
//
// `zmij` 1.0.23 is the shape this came from: its whole public API is
// `Buffer::format<F: Float>`, so a dependent of a crate that now compiles could not
// call it and was told `E0599 no method named `format` found for struct `Buffer``,
// a sentence about a misspelling where the method plainly exists. This row pins the
// message, not only the class: a refusal that says "no such method" again fails here.
//
// `withheld_method_path_refused` is the same call written as a path, and both are
// the two positions a call has.
// ---
fn main() {
    let mut buffer = helper::Buffer::new();
    let _ = buffer.format(1.0f64);
}
