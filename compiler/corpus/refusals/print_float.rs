// `println!` formats integers and bools in this build; a float would need
// Rust's `Display`, which this compiler does not have.
fn main() {
    let ratio: f64 = 0.5;
    println!("{}", ratio);
}
