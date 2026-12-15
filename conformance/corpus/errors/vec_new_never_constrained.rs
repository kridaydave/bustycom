// kind = "error"
// code = "E0282"
//
// A `Vec::new()` whose element nothing constrains is rustc's E0282, and the refusal
// names the vector's own line. `len()` is a use but not a constraint: it reads the
// length, not the slot, so it leaves the element open — the failure this guards is a
// rule that takes any use as the element's source, or one that defaults an element
// nothing wrote. Either would compile this program and print `0`, where rustc refuses
// it.
// ---
fn main() {
    let v = Vec::new();
    println!("{}", v.len());
}
