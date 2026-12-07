// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// a transcriber's `let` lands in the caller's block, and rustc's hygiene
// keeps it from shadowing the caller's `x`: the program prints 1
// ---
macro_rules! own { () => { let x = 100; } }
fn main() {
    let x = 1;
    own!();
    println!("{}", x);
}
