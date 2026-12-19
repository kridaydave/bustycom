// kind = "pass"
// stdout = "false\n"
// exit = 0
//
// The smallest program that made the old answer wrong: `[1i32, 2]` against
// `[1i32, 3]` differ in their second element, which is the fifth byte, but the
// comparison stopped after `len` bytes — two — and the first element alone decided it.
// rustc says `false`; the byte-walk said `true`.
//
// It is the acceptance test for the unit that scaled the walk, and it is a `pass`
// case now: the comparison counts elements at `size_of::<i32>`, so the second element
// is read and it decides the answer.
// ---
fn main() {
    let c = [1i32, 2];
    let d = [1i32, 3];
    println!("{}", &c[..] == &d[..]);
}
