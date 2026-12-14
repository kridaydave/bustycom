// kind = "pass"
// stdout = "9223372036854775807\n0\n255\n0\n0\n2\n-2\n2147483647\n-2147483648\n0\n127\n-128\n"
// exit = 0
//
// `as` from a float, which rustc saturates: a value past the target's range
// becomes the target's MAX or MIN and a NaN becomes zero, while the machine
// conversion alone answers `0x8000000000000000` for all of them. The three shapes
// that differ are all here — a wide target where the answer is `i64::MAX`, a
// narrow one where `300.9 as u8` is 255 and `-300.9 as u8` is 0, and a NaN — beside
// two fractional values that must still truncate toward zero, so a guard that
// clamped everything would fail on the last two lines.
// ---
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
