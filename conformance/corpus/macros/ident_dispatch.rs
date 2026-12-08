// kind = "pass"
// stdout = "36\n-6\n"
// exit = 0
//
// two arms told apart by a leading identifier, so the first match decides
// ---
macro_rules! dispatch {
    (square $x:expr) => { $x * $x };
    (negate $x:expr) => { 0 - $x };
}
fn main() {
    println!("{}", dispatch!(square 6));
    println!("{}", dispatch!(negate 6));
}
