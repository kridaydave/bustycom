// The bound reached through an annotation: the third place a length is written,
// beside a repeat's count and a type in a signature.
fn main() {
    let a: [i8; 70000] = [0; 70000];
    println!("{}", a[0]);
}
