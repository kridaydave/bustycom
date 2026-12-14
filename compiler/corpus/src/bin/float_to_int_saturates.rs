// rustc's `as` from a float saturates: past the target's range it is the target's
// MAX or MIN, and a NaN is zero. The machine conversion alone leaves
// `0x8000000000000000` for every one of those, so `1e300 as i64` read `i64::MIN`
// where rustc answers `i64::MAX`. Both a wide and a narrow target are here, and a
// fractional in-range value, because a guard that clamped every value would pass
// the edges and lose the truncation.
fn main() {
    println!("{}", 1.0e300f64 as i64);
    println!("{}", f64::NAN as i64);
    println!("{}", 300.9f64 as u8);
    println!("{}", -300.9f64 as u8);
    println!("{}", -1.0f64 as u32);
    println!("{}", 2.5f64 as i32);
    println!("{}", -2.5f64 as i32);
    println!("{}", 1.0e300f64 as i32);
    println!("{}", -1.0e300f64 as i32);
    println!("{}", f32::NAN as u64);
    println!("{}", 1.0e30f32 as i8);
    println!("{}", -1.0e30f32 as i8);
}
