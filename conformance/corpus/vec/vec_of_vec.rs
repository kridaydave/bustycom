// kind = "refuse"
// code = "BUSTY002"
// stdout = "0\n"
// exit = 0
//
// A vector whose element is another vector: rustc builds it, and this build's
// element is carried without indirection, so the shape is refused by name.
// ---
fn main() {
    let v: Vec<Vec<i32>> = Vec::new();
    println!("{}", v.len());
}
