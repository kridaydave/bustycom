// kind = "pass"
// stdout = "8\n"
// exit = 0
//
// A function may carry `#[target_feature(enable = "sse2", enable = "avx2")]`, which
// says which instruction set its body may use. rustc accepts it, and this build
// accepts it while saying what it did not apply: the backend emits baseline
// instructions and lowers the vector intrinsics these features gate to lane
// arithmetic over the value's halves, so the attribute enables nothing here.
//
// `memchr` gates both vector arms this way, so it could not compile while the
// attribute was refused by name. The value is not the point of the row — the count
// of refusals looking for this attribute is — and a `static` carrying one is still
// refused, by shape, because a value has no instructions to enable.
// ---
#[target_feature(enable = "sse2")]
unsafe fn widened(n: u8) -> u8 {
    n.wrapping_add(1)
}

#[target_feature(enable = "sse2", enable = "avx2")]
unsafe fn both(n: u8) -> u8 {
    let first = widened(n);
    first.wrapping_add(3)
}

fn main() {
    let n = 4u8;
    println!("{}", unsafe { both(n) });
}
