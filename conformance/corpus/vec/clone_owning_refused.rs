// kind = "pass"
// stdout = "2 3 ab\n"
// exit = 0
//
// `v.clone()` over a `Vec<String>`, promoted from `refuse` at its own path: rustc's
// `Clone for Vec<T>` clones each element, and cloning a `String` duplicates its
// buffer. This build used to refuse the owning element by name because a container's
// elements were copied by their bytes, which would have left two vectors pointing at
// one buffer; the clone is now the loop that clones each element through its own
// `Clone`, so the buffers are two and the lengths print as rustc's.
// ---
fn main() {
    let a = vec!["ab".to_string(), "cd".to_string()];
    let mut b = a.clone();
    b.push("ef".to_string());
    println!("{} {} {}", a.len(), b.len(), a[0]);
}
