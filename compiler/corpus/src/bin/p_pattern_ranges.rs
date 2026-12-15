// Range patterns: `lo..=hi` and `lo..hi` over an integer, a `char` and a `u8`, with a
// negative lower bound, and beside an or-pattern.
//
// rustc lowers each to two comparisons, `x >= lo && x <= hi`, and the arms are tried
// top to bottom, so the answer is decided by the order the ranges are written in and
// not by which one is closest. This program printed clap_lex's `is_number` answers,
// then a character classification and a signed one, under rustc.
fn is_number(arg: &str) -> bool {
    let mut seen_dot = false;
    let mut position_of_e = None;
    for (i, c) in arg.as_bytes().iter().enumerate() {
        match *c {
            b'0'..=b'9' => {}
            b'.' => {
                if !seen_dot && position_of_e.is_none() && i > 0 { seen_dot = true; } else { return false; }
            }
            b'e' | b'E' => {
                if position_of_e.is_none() && i > 0 { position_of_e = Some(i); } else { return false; }
            }
            _ => return false,
        }
    }
    match position_of_e {
        Some(i) => i != arg.len() - 1,
        None => true,
    }
}

fn classify(c: char) -> u8 {
    match c {
        'a'..='z' => 1,
        'A'..='Z' => 2,
        '0'..='9' => 3,
        '\n'..='\r' => 4,
        ' ' => 5,
        _ => 0,
    }
}

fn sign(x: i64) -> u8 {
    match x {
        -1000..=-1 => 1,
        0 => 2,
        1..=1000 => 3,
        1001..=100000 => 4,
        _ => 5,
    }
}

fn decade(x: i32) -> &'static str {
    match x {
        0..10 => "ones",
        10..100 => "tens",
        100..=1000 => "hundreds",
        _ => "large",
    }
}

fn main() {
    println!("{} {} {}", is_number("12") as u8, is_number("1.2e10") as u8, is_number("1e") as u8);
    println!("{} {}", classify('m'), classify('M'));
    println!("{} {} {} {}", sign(-5), sign(0), sign(999), sign(5000));
    println!("{} {} {} {}", decade(7), decade(42), decade(1000), decade(2000));
}
