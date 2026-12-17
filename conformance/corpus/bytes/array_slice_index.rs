// kind = "pass"
// stdout = "3 2 52 2\n"
// exit = 0
//
// A byte string on the base of a range index. rustc reads `b"345"` as a
// reference to promoted bytes, so the range takes a subslice of read-only data
// with no temporary to outlive; this build gives the literal's array one slot of
// the enclosing statement and slices that. rustc prints the same four answers,
// and `memchr`'s `&NEEDLE[..]` is this shape.
// ---
fn main() {
    let bytes: &[u8] = &b"345"[..];
    let head: &[u8] = &b"345"[1..3];
    let tail = &b"345"[1..];
    println!("{} {} {} {}", bytes.len(), head.len(), head[0], tail.len());
}
