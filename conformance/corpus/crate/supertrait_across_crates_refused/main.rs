// kind = "error"
// code = "E0277"
//
// `trait Tagged: Base` crossed as its own name with nothing after the colon, so a
// dependent's `impl helper::Tagged for Local` was never held to `Base` — a
// program rustc rejects with `E0277` compiled and ran here. This is the one gap
// in the metadata lens that was a silent acceptance rather than a wrong sentence.
// ---
fn main() {
    println!("{}", 1);
}

struct Local;

impl helper::Tagged for Local {}
