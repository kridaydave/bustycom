// kind = "error"
// code = "E0382"
//
// `a.into_iter()` over an array by value moves the array, so the elements a chain
// above it holds are the array's own: reading `a` afterwards is rustc's `E0382`, and
// this build moved the array into the walk for the same reason. The shape used to
// compile here with the array still owning its `String`s, which is what made the
// collected vector and the array free the same buffers twice.
// ---
fn main() {
    let a = [String::from("x"), String::from("y")];
    let v: Vec<String> = a.into_iter().collect();
    println!("{}", v.len());
    println!("{}", a[0]);
}
