// kind = "refuse"
// code = "BUSTY002"
// stdout = "2 2\n"
// exit = 0
//
// `v.clone()` over a `Vec<String>`: rustc's `Clone for Vec<T>` clones each
// element, and cloning a `String` means duplicating its buffer. This build
// copies a container's elements by their bytes, which for an owning element
// would leave two vectors pointing at one buffer and freeing it twice, so the
// owning element is refused by name instead of miscompiled.
// ---
fn main() {
    let a = vec!["ab".to_string(), "cd".to_string()];
    let b = a.clone();
    println!("{} {}", a.len(), b.len());
}
