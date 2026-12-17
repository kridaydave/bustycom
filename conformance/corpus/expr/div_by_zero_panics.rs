// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// A divisor that is zero only at run time. rustc prints its frame to stderr and
// ends the process with 101; the division is a checked operation in every rustc
// profile, so a release build panics here too. Before this case the compiler
// emitted the machine instruction alone: the divisor reached `idiv` unguarded and
// a zero ended the process with SIGILL or SIGFPE — no frame, and never 101.
// ---
fn main() {
    println!("before");
    let mut i = 0;
    while i < 1 {
        let b = i;
        println!("{}", 1 / b);
        i = i + 1;
    }
}
