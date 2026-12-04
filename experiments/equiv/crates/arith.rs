//! Integer and float arithmetic: constant folding, overflow checks, shifts.
//! Compiled at -Copt-level=0 and 3; the object code is compared byte for byte.

pub fn mix(a: u32, b: u32) -> u32 {
    let folded = 0x2a * 7 + 3;
    (a.wrapping_mul(b) ^ folded) >> 2
}

pub fn saturating(a: i64, b: i64) -> i64 {
    let sum = a.saturating_add(b);
    sum.saturating_mul(3)
}

pub fn floats(x: f64) -> f64 {
    (x * 1.5 + 2.25).sqrt().atan2(x)
}

pub fn table() -> [u8; 4] {
    [1, 2, 3, 4]
}

pub fn sum_table() -> u8 {
    table().iter().fold(0u8, |acc, x| acc.wrapping_add(*x))
}
