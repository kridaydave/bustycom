// An assignment to a binding that was never `mut`: rustc's E0384.
fn main() {
    let x = 1;
    x = 2;
    println!("{}", x);
}
