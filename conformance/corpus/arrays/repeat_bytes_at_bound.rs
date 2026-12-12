// kind = "pass"
// stdout = "0 0\n1048576\n"
// exit = 0
// ---
// The accepted side of a repeat's *byte* bound: 1048576 one-byte elements is exactly
// `MAX_REPEAT_BYTES`, and the array is framed at four times those bytes (4 MiB),
// which runs on the default stack. `repeat_bytes_over_bound.rs` is the first refused
// shape — the same count of two-byte elements — so the pair pins the ceiling from
// both sides rather than from the count alone.
fn main() {
    let a = [0u8; 1048576];
    println!("{} {}", a[0], a[1048575]);
    println!("{}", a.len());
}
