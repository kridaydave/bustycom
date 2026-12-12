// kind = "pass"
// stdout = "1543608.3\n4132377.3\n270929.63\n-156676.63\n1543608.25\n1543608.3\n0.30000000000000004\n"
// exit = 0
//
// Shortest round-trip digits, where the shortest form is exactly half way
// between the two candidates at that length: 1543608.25f32 is `1543608.3`, not
// `1543608.2`. Rust rounds the value's exact decimal away from zero at the tie;
// round-half-to-even picks the other digit, and `%g` rounds that way.
// ---
fn main() {
    println!("{}", 1543608.25f32);
    println!("{}", 4132377.25f32);
    println!("{}", 270929.625f32);
    println!("{}", -156676.625f32);
    println!("{}", 1543608.25f64);
    println!("{:?}", 1543608.25f32);
    println!("{}", 0.1f64 + 0.2);
}
