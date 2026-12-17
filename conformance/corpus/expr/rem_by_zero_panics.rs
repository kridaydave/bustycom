// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// The remainder's divisor is checked exactly as the quotient's is, and its panic
// is rustc's own sentence. A machine `idiv` computes both, so the guard is the
// same one and a missing guard traps the same way.
// ---
fn main() {
    println!("before");
    let mut i = 0;
    while i < 1 {
        let b = i;
        println!("{}", 7 % b);
        i = i + 1;
    }
}
