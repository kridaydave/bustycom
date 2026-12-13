// kind = "refuse"
// code = "BUSTY002"
// phrase = "a comparison of slices whose element is wider than a byte"
// stdout = "false\n"
// exit = 0
//
// The smallest program that made the old answer wrong: `[1i32, 2]` against
// `[1i32, 3]` differ in their second element, which is the fifth byte, but the
// comparison stopped after `len` bytes — two — and the first element alone decided it.
// rustc says `false`; the byte-walk said `true`. The pair is refused now, so the
// wrong answer has nowhere to hide, and this row is the acceptance test for the unit
// that scales the walk.
// ---
fn main() {
    let c = [1i32, 2];
    let d = [1i32, 3];
    println!("{}", &c[..] == &d[..]);
}
