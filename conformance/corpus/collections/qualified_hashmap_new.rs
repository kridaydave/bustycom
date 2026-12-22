// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// TLDR: `std::collections::HashMap::new()` answers `HashSet`'s sibling, with the
// key and the value from the annotation.
//
// `HashMap::new()` was the control in the report that found this: the imported
// spelling compiled and the qualified one answered `E0599 … for struct `HashMap``,
// which is a sentence about a struct that has the item. One spelling of one
// constructor is one resolution.
// ---
fn main() {
    let m: std::collections::HashMap<&str, u8> = std::collections::HashMap::new();
    println!("{}", m.len());
}
