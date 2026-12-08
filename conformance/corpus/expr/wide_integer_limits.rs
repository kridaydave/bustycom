// kind = "pass"
// stdout = "340282366920938463463374607431768211455 -170141183460469231731687303715884105728 170141183460469231731687303715884105727\n340282366920938463463374607431768211455\n-170141183460469231731687303715884105728\n"
// exit = 0
//
// `u128` and `i128` at their limits: the literals are read as 128-bit bit
// patterns, and `println!` writes them in decimal through the backend's own
// 128-bit routine because `printf`'s varargs have no 128-bit integer.
// ---
fn main() {
    let a: u128 = 340282366920938463463374607431768211455;
    let b: i128 = -170141183460469231731687303715884105728;
    let c: i128 = 170141183460469231731687303715884105727;
    println!("{} {} {}", a, b, c);
    println!("{}", u128::MAX);
    println!("{}", i128::MIN);
}
