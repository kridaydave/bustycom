// kind = "pass"
// stdout = "héllo — ✨\n"
// exit = 0
//
// Multi-byte UTF-8 in the literal: a compiler that counts characters where it
// should count bytes truncates this one.
// ---
fn main() { println!("héllo — ✨"); }
