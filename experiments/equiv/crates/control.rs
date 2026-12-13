//! Control flow and matching: what codegen turns into jumps and switches.
//! Arms are single values and the negative case is decided inside the catch-all,
//! because this build refuses range (`1..=9`), alternation (`10 | 20 | 30`) and
//! guard arms, and every negative integer literal.

pub fn classify(n: i32) -> &'static str {
    match n {
        0 => "zero",
        1 => "one",
        10 => "ten",
        20 => "twenty",
        _ => {
            if n < 0 {
                "negative"
            } else {
                "large"
            }
        }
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
        Some(v) => {
            if v > 10 {
                v - 10
            } else {
                v
            }
        }
        None => 0,
    }
}
