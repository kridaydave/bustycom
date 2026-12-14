// kind = "pass"
// stdout = "3 120 122\n40 50\n"
// exit = 0
//
// `v.copy_from_slice(src)` through the vector's deref to a slice, and the same
// call on a range of a vector (`numbers[..]`). Master answered `E0599` for both.
// ---
fn main() {
    let mut owned: Vec<u8> = Vec::new();
    owned.push(0);
    owned.push(0);
    owned.push(0);
    owned.copy_from_slice(b"xyz");
    println!("{} {} {}", owned.len(), owned[0], owned[2]);
    let mut numbers: Vec<i64> = Vec::new();
    numbers.push(0);
    numbers.push(0);
    let src: [i64; 2] = [40, 50];
    numbers[..].copy_from_slice(&src);
    println!("{} {}", numbers[0], numbers[1]);
}
