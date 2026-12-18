// kind = "pass"
// stdout = "false\n"
// exit = 0
//
// `&[i32]` compared with `&[i32]`: rustc answers `false` here, because the two
// elements are `1` and `257` — `01 00 00 00` and `01 01 00 00`, which differ in
// their second byte and in no other.
//
// This row was born a refusal. The byte walk that answered slice equality measured
// one byte per element, so the two four-byte elements met at their leading `01` and
// answered equal — a wrong `true` on a program rustc runs — and the pair was refused
// until the walk was scaled. The element size is now the comparison's own unit: the
// pair goes through `busty_vec_eq`, which walks `len` elements at `size_of::<i32>`
// apiece. It is a `pass` case now rather than a refusal the corpus outgrew, and it
// stays because the answer `false` is the one the old walk got wrong.
// ---
fn main() {
    let a = [1i32];
    let b = [257i32];
    println!("{}", &a[..] == &b[..]);
}
