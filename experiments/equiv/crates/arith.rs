//! Integer and float arithmetic: constant folding, overflow checks, shifts.
//! Compiled at -Copt-level=0 and 3; the object code is compared byte for byte.
//!
//! `floats` is division and remainder rather than `sqrt`/`atan2`, and
//! `sum_table` counts with a loop rather than `fold` over an iterator: this
//! build refuses those three, and a construct it refuses is a wall for the
//! conformance corpus, never an object to compare.

pub fn mix(a: u32, b: u32) -> u32 {
    let folded = 0x2a * 7 + 3;
    (a.wrapping_mul(b) ^ folded) >> 2
}

pub fn saturating(a: i64, b: i64) -> i64 {
    let sum = a.saturating_add(b);
    sum.saturating_mul(3)
}

pub fn floats(x: f64) -> f64 {
    let scaled = x * 1.5 + 2.25;
    scaled / (x - 0.5) + scaled % 3.0
}

pub fn table() -> [u8; 4] {
    [1, 2, 3, 4]
}

pub fn sum_table() -> u8 {
    let cells = table();
    let mut total = 0u8;
    let mut index = 0;
    while index < cells.len() {
        total = total.wrapping_add(cells[index]);
        index += 1;
    }
    total
}
