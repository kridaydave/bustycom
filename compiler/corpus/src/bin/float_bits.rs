pub fn main() {
    println!("{}", 1.5f64.to_bits());
    println!("{}", 0.1f64.to_bits());
    println!("{}", 1.5f32.to_bits());
    println!("{}", f64::from_bits(4607182418800017408).to_bits());
    println!("{}", f32::from_bits(1065353216).to_bits());
    let neg = f64::from_bits(9223372036854775808);
    println!("{}", neg.to_bits());
}
