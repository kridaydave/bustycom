// kind = "error"
// code = "E0603"
//
// A private function a `mod` file declares, called from the crate root: rustc's
// `E0603`. The item exists and the path resolves as far as the module; only its
// visibility stops it.
// ---
mod a;

fn main() {
    a::hidden();
}
