// kind = "error"
// code = "E0308"
//
// A parameter declared `&[u8]` with no `AsRef` bound takes a slice, not the
// `String` that owns one: rustc refuses the constructor here, and this build now
// does too. `path/fs_write_views.rs` is the position where rustc *does* accept a
// `String` — `fs::write`'s `contents`, whose signature carries the bound.
// ---
fn digest(bytes: &[u8]) -> usize {
    bytes.len()
}

fn main() {
    println!("{}", digest(String::from("ab")));
}
