// An array whose element is an array: `Ty` carries its element without
// indirection, so a nested array row is a shape this build does not lay out.
fn main() {
    let m: [[i32; 2]; 2] = [[1, 2], [3, 4]];
    println!("{}", m[0][1]);
}
