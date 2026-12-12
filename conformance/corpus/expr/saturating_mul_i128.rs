// kind = "pass"
// stdout = "i128 imm 170141183460469231731687303715884105727\ni128 imm -170141183460469231731687303715884105728\ni128 imm 170141183460469231731687303715884105727\ni128 imm 170141183460469231731687303715884105727\ni128 fits 170141183460469231731687303715884105727\ni128 fits -170141183460469231731687303715884105728\ni128 fits 36893488147419103232\ni128 fits -18446744073709551616\ni128 edge -170141183460469231731687303715884105727\ni128 edge 0\ni128 loc 170141183460469231731687303715884105727\ni128 chk Some(170141183460469231731687303715884105727) None\nu128 imm 340282366920938463463374607431768211455\nu128 imm 340282366920938463463374607431768211455\nu128 fits 340282366920938463463374607431768211455\nu128 chk Some(340282366920938463463374607431768211455)\n"
// exit = 0
//
// A 128-bit multiply asks a compiler-rt helper whether the product fits, and the helper
// call decides how the operands and the flag are kept: they live in slots, because a call
// destroys every register but the frame, and the flag is set after the call returns.
//
// A product that fits must not be clamped (`i128::MAX * 1`, `2^64 * 2`), and the one
// division the check cannot ask for is `MIN / -1`, which faults.
// ---
fn main() {
    let max: i128 = 170141183460469231731687303715884105727;
    let min: i128 = -170141183460469231731687303715884105728;
    println!("i128 imm {}", max.saturating_add(1));
    println!("i128 imm {}", min.saturating_sub(1));
    println!("i128 imm {}", max.saturating_mul(2));
    println!("i128 imm {}", min.saturating_mul(-1));
    println!("i128 fits {}", max.saturating_mul(1));
    println!("i128 fits {}", min.saturating_mul(1));
    println!("i128 fits {}", 18446744073709551616i128.saturating_mul(2));
    println!("i128 fits {}", (-1i128).saturating_mul(18446744073709551616i128));
    println!("i128 edge {}", (-1i128).saturating_mul(max));
    println!("i128 edge {}", (0i128).saturating_mul(min));
    println!("i128 loc {}", max.saturating_mul(1i128));
    println!("i128 chk {:?} {:?}", max.checked_mul(1), min.checked_mul(-1));
    let uhi: u128 = 340282366920938463463374607431768211455;
    println!("u128 imm {}", uhi.saturating_add(1));
    println!("u128 imm {}", uhi.saturating_mul(2));
    println!("u128 fits {}", 18446744073709551616u128.saturating_mul(18446744073709551616u128));
    println!("u128 chk {:?}", uhi.checked_mul(1));
}
