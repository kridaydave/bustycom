// kind = "pass"
// stdout = "2 3\n"
// exit = 0
//
// `core::time::Duration` is the `std::time::Duration` this build declares, reached
// by the path rustc declares it at — through a `use` and written inline as a
// qualified path, because one is a name the import pass binds and the other is the
// module walk.
//
// This case was a `refuse` on the import: `core::time` shipped as a module and
// `Duration` was not built in it, because the floor declared the type under `std`
// and rustc's `core` path for it was written nowhere. The name is now bound at the
// second path as a `pub use` of the first — one def, two spellings — so the refusal
// is gone and the program compiles. A refusal the compiler outgrew is `promote` debt,
// and flipping it to `pass` is how the debt is paid.
//
// `as_millis` stays refused by name (a `u128` this build does not read out), so the
// values printed here are the sub-second splits, which are byte reads of a layout
// `duration_layout` already pins.
// ---
use core::time::Duration;

fn main() {
    let span = Duration::from_millis(2);
    let inline = core::time::Duration::from_micros(3000);
    println!("{} {}", span.subsec_millis(), inline.subsec_millis());
}
