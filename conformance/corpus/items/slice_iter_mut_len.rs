// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// `slice::IterMut` answers `len()` — syn's `PrivateIterMut::len` calls it
// (`punctuated.rs:972`); the floor's mutable slice walk carries remaining
// length.
// ---
fn remaining(it: &std::slice::IterMut<u8>) -> usize { it.len() }
fn main() { println!("ok"); }
