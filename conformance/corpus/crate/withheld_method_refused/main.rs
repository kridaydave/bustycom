// kind = "refuse"
// code = "BUSTY002"
// phrase = "exports `Buffer::format`, which is generic"
// stdout = ""
// exit = 0
//
// A public method that declares type parameters of its own is a name the
// dependency exports and this image cannot carry — `BUSTYMETA7` has no generics in
// it — so the call is refused **by name**, with the shape that withheld it, the way a
// `withheld` record answers a path.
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
