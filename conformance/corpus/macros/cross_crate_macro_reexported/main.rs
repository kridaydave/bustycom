// kind = "refuse"
// code = "BUSTY002"
// stdout = "5\n"
// exit = 0
//
// A PIN, NOT A PROOF. rustc builds this and prints 5: `mid` re-exports `inner`'s
// macro (`pub use inner::m;`), and a path reaches it. bustc declines it by name,
// because the image carries a crate's `#[macro_export]` set and no record of a
// macro it re-exported from another crate — so a name missing from that set cannot
// be proved absent, and the refusing sentence says exactly that.
//
// This row exists to stop the refusal becoming a false statement: answering
// `E0433: cannot find `m` in `mid`` for this program would tell a user to fix an
// import that is correct, and no conformance lane would see the difference.
// ---
fn main() {
    println!("{}", mid::m!());
}
