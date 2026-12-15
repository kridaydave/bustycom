// kind = "pass"
// stdout = "9 kept\n"
// exit = 0
//
// A `#[cfg]` on a *statement* decides whether that statement is written at all,
// and the statement that survives carries no attribute it still has to answer
// for: rustc drops the `#[cfg]` once the predicate is settled. `proc-macro2`
// writes both halves of this on every target — `#[cfg(span_locations)] let lo =
// input.off;` (dropped here) and `#[cfg(not(span_locations))] let _ = cursor;`
// (kept, and refused for the attribute alone before this case).
//
// The dropped half names a binding that does not exist, so a build that kept it
// fails on the name rather than passing quietly. The kept half is a `let` and a
// macro statement, the two shapes a statement attribute is written on.
// ---
fn main() {
    #[cfg(feature = "span_locations")]
    let lo = missing_on_this_host;
    #[cfg(not(feature = "span_locations"))]
    let lo = 9u32;
    #[cfg(not(feature = "span_locations"))]
    println!("{} kept", lo);
    #[cfg(feature = "span_locations")]
    println!("{} gated", lo);
}
