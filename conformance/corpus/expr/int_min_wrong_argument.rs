// kind = "error"
// code = "E0308"
//
// `min`, `max` and `clamp` were already answered on a number receiver by the
// integer method table, so this pair is the control for that half of the gap: an
// argument of another type is rustc's `E0308` on the receiver's own type, and it
// stays `E0308` — not `E0599` — after `cmp` joined them.
// ---
fn main() {
    println!("{:?}", 1u8.min("x"));
}
