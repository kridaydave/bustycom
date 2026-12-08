// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// a local a transcriber writes is renamed per expansion, so the `x` the call
// site passes is the call site's: rustc prints 1 and so does this
// ---
macro_rules! with_x { ($e:expr) => {{ let x = 7; $e }} }
fn main() {
    let x = 1;
    println!("{}", with_x!(x));
}
