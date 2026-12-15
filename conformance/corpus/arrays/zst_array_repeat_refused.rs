// kind = "error"
// code = "E0277"
//
// `[Z; 4]` needs an element that can be repeated, and `Z` implements nothing: the
// repeat copies its value once per element, so the bound rustc asks for is `Copy`
// and this build names the same one. The array-of-nothing itself is admitted — a
// zero-sized element has an address and no bytes — so what refuses here is the
// bound and not the shape, which is the distinction the case is for.
// ---
struct Z;

fn main() {
    let values = [Z; 4];
    println!("{}", values.len());
}
