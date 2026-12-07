// A cast is not an operator this layer has.
fn main() {
    let x: i64 = 1;
    let y = x as i32;
    println!("{}", y);
}
