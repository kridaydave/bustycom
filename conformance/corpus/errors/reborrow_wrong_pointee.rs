// kind = "error"
// code = "E0308"
//
// A reborrow does not change what the reference points at: `&mut i64` where a
// `&u32` is wanted is rustc's `E0308`, not a reborrow. The pointee is compared
// (after settling), not waved through by the `mutable` word alone.
// ---
fn take(x: &u32) -> u32 {
    *x
}

fn main() {
    let mut v = 3i64;
    let m = &mut v;
    println!("{}", take(m));
}
