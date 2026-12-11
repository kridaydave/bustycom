// kind = "pass"
// stdout = "4607182418800017408\n1\n1065353216\n42\n42\n42\n3.5\n"
// exit = 0
// ---
fn main() {
    println!("{}", 1.0f64.to_bits());
    println!("{}", f64::from_bits(4607182418800017408));
    println!("{}", f32::from_bits(1065353216).to_bits());
    println!("{}", (-42i32).abs());
    println!("{}", (-42i64).abs());
    println!("{}", (-42i128).abs());
    println!("{}", 3.5f64.abs());
}
