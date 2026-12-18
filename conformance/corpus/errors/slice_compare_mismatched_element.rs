// kind = "error"
// code = "E0277"
//
// `&[u8]` compared with `&[i8]`: rustc's `PartialEq for [A]` needs an `A:
// PartialEq<B>`, and `u8` has no `PartialEq<i8>`, so the program is `E0277` on the
// **element** pair and not on the slices. This build admitted the pair because both
// elements are one byte wide and the slice equality is a `len`-byte walk, which
// answered a question rustc refuses to ask: the program printed `true` and exited 0,
// so no lane that only runs programs could see it. The pair is one element type on
// both sides now, and this row is the one that holds it there — the sentence must
// name `u8` and `i8`, since "wider than a byte" is the wrong cause for a pair that
// is exactly one byte wide on both sides.
// ---
fn main() {
    let a: &[u8] = &[1, 2, 3];
    let b: &[i8] = &[1, 2, 3];
    println!("{}", a == b);
}
