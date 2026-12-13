// A float method just past the arithmetic this build implements: rustc calls
// `sqrt`, this build has no libm surface and refuses the call by name rather
// than linking a builtin it does not have.
fn main() {
    let x: f64 = 4.0;
    println!("{}", x.sqrt());
}
