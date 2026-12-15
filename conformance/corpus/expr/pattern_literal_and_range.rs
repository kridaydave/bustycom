// kind = "pass"
// stdout = "1 1\n1 0\n0 1\n0 1\n1 2 3 4 5 6\n0 0\n5 1 2 3 5\n"
// exit = 0
//
// ---
// A pattern is a value, and the values it may name are the literals the language
// has: a `char` (`'a'`), a byte (`b'.'`, a `u8` like the integer it is), a negated
// integer (`-1`), and a range of any of those (`b'0'..=b'9'`, `'a'..='z'`,
// `-1000..=-1`, and the half-open `1001..=100000` written as an inclusive one).
//
// The first function is clap_lex's `is_number`, character for character, apart from
// one spelling: it reads `match *c`, because a literal pattern against a `&u8`
// scrutinee needs rustc's default binding modes and this build does not have them
// yet. The answers are clap_lex's — `.5` and `1e` are not numbers, `1.` and `1.e5`
// are — so the range and the byte-literal arms are the only thing between this
// build and that crate's `is_number`.
//
// The second pair pins the edges: a range's bounds are inclusive at both ends for
// `..=`, the last `char` in the widening arm is `'\u{ffff}'` and `'\u{10ffff}'`
// falls through, and a range whose lower bound is negative compares as one signed
// value rather than a wrapped one.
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
        '\u{7f}'..='\u{ffff}' => 6,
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

fn main() {
    println!("{} {}", is_number("12") as u8, is_number("1.5") as u8);
    println!("{} {}", is_number("1.2e10") as u8, is_number("1e") as u8);
    println!("{} {}", is_number(".5") as u8, is_number("1.") as u8);
    println!("{} {}", is_number("abc") as u8, is_number("1.e5") as u8);
    println!("{} {} {} {} {} {}", classify('m'), classify('M'), classify('5'), classify('\n'), classify(' '), classify('\u{7f}'));
    println!("{} {}", classify('!'), classify('\u{10ffff}'));
    println!("{} {} {} {} {}", sign(-5000), sign(-1), sign(0), sign(42), sign(700000));
}
