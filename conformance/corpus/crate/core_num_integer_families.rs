// kind = "pass"
// stdout = "true true false true\ntrue true true\n255 0 255\n-107 18446744073709551615\n4 255 232\n7 -128 7\n0 1 6\n250 7\n216 3\n4 true\n244 true\ntrue 4\n"
// exit = 0
//
// The integer method families the dependency tree calls, on the widths it calls
// them on: `checked_*` (`csv`, `memchr`, `proc-macro2`, `serde_core`, `serde_json`,
// 7 crates for `checked_add`), `saturating_*` (5 crates), `wrapping_*` (`memchr`,
// `ryu`, `serde_json`, `zmij`), the bit reads (`leading_zeros`, `trailing_zeros`,
// `count_ones`, `swap_bytes`), `unsigned_abs`, `overflowing_*`, `pow` and `ilog10`.
//
// Each row is an answer, not a call: a `checked_add` that answered `Some(4)` where
// the width overflows, or a `saturating_add` that wrapped, would print the other
// number here. The rows that separate the three families are the ones worth reading:
// `250u8 + 10` is `None` checked, `255` saturating and `4` wrapping, and `0u8 - 1`
// is `None` checked, `0` saturating and `255` wrapping.
//
//   - `checked_div(0)` and `checked_rem(0)` are `None` rather than a trap;
//   - `checked_neg` on `255u8` is `None`, because the sign has no room;
//   - `wrapping_abs` on `i32::MIN`-adjacent values: `-128i8.wrapping_abs()` is
//     `-128`, which is the answer that says it wrapped instead of trapping;
//   - `overflowing_*` hands back the value *and* the flag, and both are printed.
// ---
fn main() {
    let small: u8 = 250;
    let wide: u64 = 18446744073709551610;
    let signed: i32 = -7;
    println!(
        "{} {} {} {}",
        small.checked_add(10).is_none(),
        wide.checked_add(10).is_none(),
        small.checked_sub(20).is_none(),
        small.checked_mul(2).is_none()
    );
    println!("{} {} {}", 10u8.checked_div(0).is_none(), 10u8.checked_rem(0).is_none(), 255u8.checked_neg().is_none());
    println!("{} {} {}", small.saturating_add(10), small.saturating_sub(255), small.saturating_mul(2));
    println!("{} {}", signed.saturating_sub(100), wide.saturating_add(10));
    println!("{} {} {}", small.wrapping_add(10), 0u8.wrapping_sub(1), small.wrapping_shl(2));
    println!("{} {} {}", signed.wrapping_abs(), (-128i8).wrapping_abs(), signed.wrapping_neg());
    println!("{} {} {}", small.leading_zeros(), small.trailing_zeros(), small.count_ones());
    println!("{} {}", small.swap_bytes(), signed.unsigned_abs());
    println!("{} {}", 6u8.pow(3), 1000u64.ilog10());
    let (value, overflow) = small.overflowing_add(10);
    println!("{} {}", value, overflow);
    let (product, spilled) = small.overflowing_mul(2);
    println!("{} {}", product, spilled);
    println!("{} {}", 3u8.checked_pow(7).is_none(), 2u8.checked_shl(1).unwrap());
}
