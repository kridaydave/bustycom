// kind = "error"
// code = "E0614"
//
// `*` on a number: rustc's "type `{integer}` cannot be dereferenced", and the
// same code here.
// ---
fn main() {
    let x = 5i64;
    let y = *x;
    println!("{}", y);
}
