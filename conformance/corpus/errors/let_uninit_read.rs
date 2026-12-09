// kind = "error"
// code = "E0381"
//
// A binding declared with no initializer and read before any assignment reaches
// it: rustc's definite-assignment rule, and the same code here.
// ---
fn main() {
    let x: i64;
    println!("{}", x);
}
