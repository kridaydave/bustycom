// kind = "pass"
// stdout = "0 0\n-1 -5\n0 0\n-1 -4\n8 -8\n5 9223372036854775807\n"
// exit = 0
//
// `midpoint` truncates toward zero, as `(self + rhs) / 2` does, so a negative odd
// sum is one step above its floor. Every pair below has a sum the floor formula and
// the truncation disagree on, in both signs, beside the even sums they agree on and
// the extremes that cannot be added at all.
// ---
fn main() {
    println!("{} {}", (-1i32).midpoint(0), (0i32).midpoint(-1));
    println!("{} {}", (-3i64).midpoint(0), (-5i32).midpoint(-6));
    println!("{} {}", i8::MIN.midpoint(i8::MAX), i64::MIN.midpoint(i64::MAX));
    println!("{} {}", (-1i64).midpoint(-2), (-7i16).midpoint(-2));
    println!("{} {}", 7i64.midpoint(9), (-9i64).midpoint(-7));
    println!("{} {}", 5u32.midpoint(6), u64::MAX.midpoint(0));
}
