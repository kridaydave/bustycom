// kind = "refuse"
// code = "BUSTY002"
// stdout = "2 ab\n"
// exit = 0
//
// `Vec::from(&slice)` over `String` elements: rustc clones each element out of
// the borrowed slice. This build copies a container's elements by their bytes,
// which for an owning element would leave two owners of one buffer and free it
// twice, so the owning element is refused by name rather than miscompiled. (An
// array *literal* of the same elements is answered, because there the elements
// are moved rather than cloned.)
// ---
fn main() {
    let src = ["ab".to_string(), "cd".to_string()];
    let v = Vec::from(&src[..]);
    println!("{} {}", v.len(), v[0]);
}
