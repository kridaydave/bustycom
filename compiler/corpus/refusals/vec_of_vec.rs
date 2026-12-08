// A vector whose element is another vector. `Ty` carries a vector's element
// without indirection, so this build has no layout for one.
fn main() {
    let v: Vec<Vec<i32>> = Vec::new();
    println!("{}", v.len());
}
