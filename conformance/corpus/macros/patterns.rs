// kind = "pass"
// stdout = "1\n0\n"
// exit = 0
//
// `$pattern:pat` transcribed into a `match` arm
// ---
macro_rules! classify {
    ($pattern:pat) => { match 2 { $pattern => 1, _ => 0 } };
}
fn main() {
    println!("{}", classify!(2));
    println!("{}", classify!(3));
}
