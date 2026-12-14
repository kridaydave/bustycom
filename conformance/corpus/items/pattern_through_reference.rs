// kind = "pass"
// stdout = "digit lower upper other end\ntrue false yes\nno true false\nin range\nsmall\nlarge\n"
// exit = 0
//
// A scalar pattern through a reference: match ergonomics, which rustc applies to
// every reference and this build applied to a struct's but not to a scalar's. The
// `&u8` an `iter()` yields is what a byte scanner writes — `clap_lex`'s `is_number`
// is this case's first function almost line for line — and until it passed, a range
// pattern against that reference was refused while the by-value spelling was
// accepted.
//
// Both halves are here on purpose: the by-value `by_value` and the by-reference
// `class` are one rule, so a build that answers one and refuses the other fails the
// row. Beside them a `&char` range, a `&bool` literal, a `&mut` scrutinee and a
// reference to a local that changes between two matches — a test that read the
// address instead of the pointee would match `_` every time.
// ---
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
