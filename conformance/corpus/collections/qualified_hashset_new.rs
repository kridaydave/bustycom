// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// TLDR: `std::collections::HashSet::new()` reads as `HashSet::new()` does.
//
// The hash table's constructor is gated on the element this build can hash, and
// the gate is reached by the def the path names — which a qualified path had no way
// of reaching while the table assumed one segment. rustc compiles the line.
// ---
fn main() {
    let s: std::collections::HashSet<u8> = std::collections::HashSet::new();
    println!("{}", s.len());
}
