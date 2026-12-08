// kind = "pass"
// stdout = "44 100\n64\n50\n3 0\n-100\n-106\n1\n0\n"
// exit = 0
// ---
// The integer methods a bit-scan and a checked add are written with. Every
// wrapping_* result is the arithmetic at the type's own width, a checked one
// reports the overflow it could not hold, and the two zero counts read the value
// as a bit pattern.
fn main() {
    let a: u8 = 200;
    println!("{} {}", a.wrapping_add(100), a.wrapping_sub(100));
    println!("{}", a.wrapping_shl(3));
    println!("{}", a.wrapping_shr(2));
    println!("{} {}", a.trailing_zeros(), a.leading_zeros());
    let b: i8 = 100;
    println!("{}", b.wrapping_neg());
    println!("{}", b.wrapping_add(50));
    println!("{}", if b.checked_add(100).is_none() { 1 } else { 0 });
    println!("{}", if b.checked_add(10).is_none() { 1 } else { 0 });
}
