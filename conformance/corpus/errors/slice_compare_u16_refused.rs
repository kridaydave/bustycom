// kind = "refuse"
// code = "BUSTY002"
// phrase = "a comparison of slices whose element is wider than a byte"
// stdout = "false\n"
// exit = 0
//
// Two bytes wide: `[256u16]` against `[0u16]` are unequal in rustc and were read as
// equal by a walk that measured the first byte of each element. The same wrong answer
// as `&[i32]`, one width down, which is why the width rule is a rule and not a
// special case for 32-bit elements.
// ---
fn main() {
    let e = [256u16];
    let f = [0u16];
    println!("{}", &e[..] == &f[..]);
}
