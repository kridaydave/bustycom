// kind = "error"
// code = "E0308"
//
// A `&str` is not a `&[u8]`. rustc reaches a byte parameter through
// `AsRef<[u8]>` — `fs::write`'s `contents` is one — and a plain function that
// declares `&[u8]` has no such bound, so `h(s)` with `s: &str` is E0308. This
// build accepted it for every `&[u8]` parameter until the view was tied to the
// parameters whose rustc signature is `C: AsRef<[u8]>`; `path/fs_write_views.rs`
// is the other side of that line.
// ---
fn h(bytes: &[u8]) -> usize {
    bytes.len()
}

fn main() {
    let s: &str = "abc";
    println!("{}", h(s));
}
