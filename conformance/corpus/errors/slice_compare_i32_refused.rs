// kind = "refuse"
// code = "BUSTY002"
// phrase = "a comparison of slices whose element is wider than a byte"
// stdout = "false\n"
// exit = 0
//
// `&[i32]` compared with `&[i32]`: rustc answers `false` here, because the two
// elements are `1` and `257`.
// This build refuses the pair by name — see `slice_compare_i32_prefix_refused` for the
// program that showed why: its comparison walked one byte per element, so the two
// four-byte elements met at their leading `01` and answered equal. An element wider
// than a byte needs the comparison scaled by `size_of`, which this build does not do
// yet, and a wrong `true` is the one answer the corpus cannot paper over.
// ---
fn main() {
    let a = [1i32];
    let b = [257i32];
    println!("{}", &a[..] == &b[..]);
}
