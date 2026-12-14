// kind = "pass"
// stdout = "up 65345 \uff21 1 65313\nup 65370 \uff3a 1 65338\nlo 65313 \uff41 1 65345\nlo 65338 \uff5a 1 65370\n"
// exit = 0
//
// The fullwidth Latin letters, U+FF21 and U+FF41, one offset apart, in
// the block a program that reads East Asian text case maps.
//
// Red on master's bustc, which printed the input back for
// 4 of these 4 rows.
// ---
fn upper(c: char) {
    println!(
        "up {} {} {} {}",
        c as u32,
        c.to_uppercase(),
        c.to_uppercase().count(),
        c.to_uppercase().next().unwrap() as u32
    );
}

fn lower(c: char) {
    println!(
        "lo {} {} {} {}",
        c as u32,
        c.to_lowercase(),
        c.to_lowercase().count(),
        c.to_lowercase().next().unwrap() as u32
    );
}

fn main() {
    upper('\u{ff41}');
    upper('\u{ff5a}');
    lower('\u{ff21}');
    lower('\u{ff3a}');
}
