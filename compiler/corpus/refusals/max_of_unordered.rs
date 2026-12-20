fn main() {
    let v = vec![1.0f64, 2.0];
    println!("{}", v.iter().max().unwrap_or(&0.0));
}
