// kind = "pass"
// stdout = "1 true\n"
// exit = 0
//
// TLDR: `HashMap::with_capacity(n)` builds the empty table rustc's does, and the
// first insert lands in it.
//
// The table refused the constructor by name under `BUSTY002` while rustc has it on
// every one of its maps and sets. The `n` is read as the `usize` the parameter is
// and is a reserve hint the runtime allocates from on its own; the table a program
// observes — empty, then one entry after the insert — is the same one `new()`
// builds, and `capacity()` is a method this build refuses by name, so the hint is
// not something a program can read back.
// ---
use std::collections::HashMap;

fn main() {
    let mut counts: HashMap<u32, u8> = HashMap::with_capacity(8);
    counts.insert(3u32, 1u8);
    println!("{} {}", counts.len(), counts.contains_key(&3u32));
}
