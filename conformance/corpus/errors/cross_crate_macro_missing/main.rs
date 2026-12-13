// kind = "error"
// code = "E0432"
// notes = "an import of a macro the dependency does not export is an unresolved import, named where it was written, not a macro this file failed to find"
//
// `voice` exports `shout` and nothing else. The import names a macro that does
// not exist, so the answer is rustc's `E0432` — with the import quoted — rather
// than a sentence about this crate's macro scope, which would blame a name the
// file imported from somewhere else.
// ---
use voice::hush;

fn main() {
    println!("{}", hush!());
}
