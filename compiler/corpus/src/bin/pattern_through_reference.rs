// A scalar pattern through a reference: match ergonomics over `&u8`, `&char` and
// `&bool`, beside the by-value spelling of the same range so one row holds the
// claim that they are one rule. The `&u8` an `iter()` yields is what a byte
// scanner writes (`clap_lex`'s `is_number`), and a test that compared the address
// rather than the pointee would match `_` every time.
fn class(c: &u8) -> &'static str {
    match c {
        b'0'..=b'9' => "digit",
        b'a'..=b'z' => "lower",
        b'A'..=b'Z' => "upper",
        _ => "other",
    }
}

fn letter(c: &char) -> bool {
    match c {
        'a'..='z' => true,
        _ => false,
    }
}

fn flag(b: &bool) -> &'static str {
    match b {
        true => "yes",
        false => "no",
    }
}

fn by_value(b: u8) -> bool {
    match b {
        0..=9 => true,
        _ => false,
    }
}

fn main() {
    let text = "7qQ-";
    for c in text.as_bytes() {
        print!("{} ", class(c));
    }
    println!("end");
    println!("{} {} {}", letter(&'m'), letter(&'M'), flag(&true));
    println!("{} {} {}", flag(&false), by_value(5), by_value(50));

    let mut n = 42u8;
    let r = &mut n;
    println!("{}", match r { 40..=44 => "in range", _ => "out" });

    let mut a = 3u8;
    *r = 3;
    println!("{}", match &a { 0..=9 => "small", _ => "large" });
    a = a + 200;
    println!("{}", match &a { 0..=9 => "small", _ => "large" });
}
