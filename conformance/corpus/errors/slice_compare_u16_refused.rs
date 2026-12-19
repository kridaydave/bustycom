// kind = "pass"
// stdout = "false\n"
// exit = 0
//
// Two bytes wide: `[256u16]` against `[0u16]` are unequal in rustc and were read as
// equal by a walk that measured the first byte of each element. The same wrong answer
// as `&[i32]`, one width down, which is why the width rule is a rule and not a
// special case for 32-bit elements.
//
// The promotion landed with the slice's element order: `00 01` against `00 00` is
// `256 > 0` in the value's order and `memcmp`'s answer the other way round, so this
// row also pins that the width reaches the comparator and not only the count.
// ---
fn main() {
    let e = [256u16];
    let f = [0u16];
    println!("{}", &e[..] == &f[..]);
}
