// kind = "pass"
// stdout = "3 -7 5\n5 -5 2\n9 200 3\n8 -8 9223372036854775807\n-1 0 1\n170141183460469231731687303715884105727 255 -128\n"
// exit = 0
//
// The comparison methods a crate's argument parsing is written with: `max`, `min`,
// `clamp`, `midpoint` and `signum`, at four widths and both signednesses.
// ---
// The comparison methods a crate's argument parsing is written with: `max`, `min`,
// `clamp`, `midpoint` and `signum`, at four widths and both signednesses.
fn main() {
    let a: i64 = -7;
    let b: i64 = 3;
    println!("{} {} {}", a.max(b), a.min(b), 5i64.max(3));
    println!("{} {} {}", 10i64.clamp(2, 5), (-10i64).clamp(-5, 5), 2i64.clamp(2, 2));
    println!("{} {} {}", 200u8.min(9), 200u8.max(9), 0u8.clamp(3, 7));
    println!("{} {} {}", 7i64.midpoint(9), (-9i64).midpoint(-7), u64::MAX.midpoint(0));
    println!("{} {} {}", (-5i32).signum(), 0i32.signum(), 9i32.signum());
    println!("{} {} {}", i128::MIN.max(i128::MAX), 255u8.max(1), i8::MIN.min(i8::MAX));
}
