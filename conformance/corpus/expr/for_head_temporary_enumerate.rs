// kind = "pass"
// stdout = "0 a\n1 b\n"
// exit = 0
//
// A `for` head that builds a temporary and reads it through `enumerate()`: rustc's
// head keeps the vector alive until the loop ends, so each turn reads `a` and then
// `b`. This build's head walked a value the chain materialised in a block of its
// own, so the vector was released before the first turn and the body read freed
// heap — this program SEGFAULTED (exit 139, no output at all), and the `u8`
// spelling beside it printed `4`, `48`, `52` and `16` on four runs of one build.
//
// The fix is the extension rustc's desugaring has: the sequence the head's chain
// reads is bound to a name in front of the loop, so the block that owns it ends
// with the loop. `.iter()` alone in a head already did this; a chain over it
// (`enumerate`, `map`, `copied`) reached the materialising path instead, and the
// head is what paid.
// ---
fn main() {
    for (i, x) in vec!["a", "b"].iter().enumerate() {
        println!("{} {}", i, x);
    }
}
