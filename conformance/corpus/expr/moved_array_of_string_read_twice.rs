// kind = "error"
// code = "E0382"
//
// An array of a buffer-owning element is moved by a whole-value read: copying it
// would hand one allocation to two owners, and the second drop frees a block the
// first already released. The element is what decides it, not the array's shape.
// ---
fn main() {
    let a = [String::from("x"), String::from("y")];
    let b = a;
    let c = a;
    println!("{} {}", b[0], c[1]);
}
