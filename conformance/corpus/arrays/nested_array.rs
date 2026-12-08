// kind = "refuse"
// stdout = "2\n"
// exit = 0
// code = "BUSTY002"
//
// An array whose element is an array. rustc builds it; this compiler's array
// element is carried without indirection, so the shape is refused by name.
// ---
fn main() {
    let m: [[i32; 2]; 2] = [[1, 2], [3, 4]];
    println!("{}", m[0][1]);
}
