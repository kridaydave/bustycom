// kind = "pass"
// stdout = "inf\nNaN\n-inf\ninf\n-inf\nNaN\n"
// exit = 0
// ---
fn main() {
    println!("{}", f64::INFINITY);
    println!("{}", f64::NAN);
    println!("{}", f64::NEG_INFINITY);
    println!("{}", f32::INFINITY);
    println!("{}", f32::NEG_INFINITY);
    println!("{}", f32::NAN);
}
