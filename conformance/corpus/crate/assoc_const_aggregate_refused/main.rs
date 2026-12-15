// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
//
// An associated constant whose initialiser is an *aggregate* — `Self(1 << 0)` — is
// a shape this image cannot carry a value for: a record holds a scalar, and the
// value here is built by an expression. It is refused **by name**, with the shape
// that withheld it, rather than dropped.
//
// This is the row that tells the difference: before the record existed the same
// program was `E0599 cannot find variant `BOLD` in struct `Eff``, which is a
// statement about a misspelling rather than about this build's surface.
// ---
fn main() {
    let _ = helper::Eff::BOLD;
}
