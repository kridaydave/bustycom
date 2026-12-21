// kind = "pass"
// stdout = ""
// exit = 0
//
// A public method that declares type parameters of its own **runs** across a crate
// boundary: `Buffer::format<F>` is `{ let _ = value; self.digits }` — one field read
// and a return — and `BUSTYBODY5`'s `read` record spells it, so the image carries the
// body and the dependent compiles the instantiation itself.
//
// `zmij` 1.0.23 is the shape this came from: its whole public API is
// `Buffer::format<F: Float>`. While the format had no record for a field read the row
// was published and its body was withheld, so the call was refused by name rather
// than resolved into a call that would fail at the instantiation. That refusal is
// gone because the body crosses now, and this row pins the **run**: a change that
// withholds this body again fails here, in the direction that costs a crate.
//
// `withheld_method_path_refused` is the same call written as a path, and both are
// the two positions a call has.
// ---
fn main() {
    let mut buffer = helper::Buffer::new();
    let _ = buffer.format(1.0f64);
}
