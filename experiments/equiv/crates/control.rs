//! Control flow and matching: what codegen turns into jumps and switches.

pub fn classify(n: i32) -> &'static str {
    match n {
        i32::MIN => "min",
        -1 => "neg-one",
        0 => "zero",
        1..=9 => "small",
        10 | 20 | 30 => "tens",
        _ if n < 0 => "negative",
        _ => "large",
    }
}

pub fn loops(n: u32) -> u32 {
    let mut total = 0;
    let mut i = 0;
    while i < n {
        i += 1;
        if i % 3 == 0 {
            continue;
        }
        total += i * 2;
    }
    for k in 0..4 {
        total ^= k;
    }
    total
}

pub fn options(maybe: Option<u8>) -> u8 {
    match maybe {
        Some(v) if v > 10 => v - 10,
        Some(v) => v,
        None => 0,
    }
}
