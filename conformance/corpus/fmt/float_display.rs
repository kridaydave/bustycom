// kind = "pass"
// stdout = "3.5\n0.1\n100000000000000000000\n2.0\n1e16\nNaN\ninf\n-0.0\n"
// exit = 0
// ---
fn main() {
    println!("{}", 3.5f64);
    println!("{}", 0.1f32);
    println!("{}", 1e20f64);
    println!("{:?}", 2.0f64);
    println!("{:?}", 1e16f64);
    println!("{}", 0.0f64 / 0.0);
    println!("{}", 1.0f64 / 0.0);
    println!("{:?}", -0.0f64);
}
