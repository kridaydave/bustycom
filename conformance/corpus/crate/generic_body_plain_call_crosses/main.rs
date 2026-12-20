// kind = "pass"
// stdout = "22\n"
// exit = 0
//
// A **plain call** inside a generic body, called across a crate boundary. The
// format used to spell a call only when a declared bound promised it, so
// `an rvalue of shape call (only a use of a value is carried)` withheld almost
// every real body — a free function call is the commonest statement there is.
//
// The callee crosses as the path the image publishes (`twice`), which the
// dependent resolves to the def its image registers; it is not a bound call, which
// names a row of a trait's declaration and no `DefId` at all.
// ---
fn main() {
    println!("{}", helper::via(3u8));
}
