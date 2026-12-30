// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// `iter::Empty<T>` implements `Clone` in std (derived). syn's generic
// `impl<I: ... + Clone> IterTrait for I` re-checks `self.clone()` at
// `I` set to `Empty<&Field>`, so the floor needs the row rather than leaving the
// reference's own clone to answer.
// ---
use std::iter::{empty, Empty};
fn main() { let e: Empty<u8> = empty(); let e2 = e.clone(); let _ = e2; println!("ok"); }
