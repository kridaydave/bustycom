// kind = "pass"
// stdout = "7\n10\n"
// exit = 0
//
// `$($t:tt)+` carried through unchanged, precedence untouched
// ---
macro_rules! passthrough {
    ($($tokens:tt)+) => { $($tokens)+ };
}
fn main() {
    println!("{}", passthrough!(1 + 2 * 3));
    println!("{}", passthrough!(9) + 1);
}
