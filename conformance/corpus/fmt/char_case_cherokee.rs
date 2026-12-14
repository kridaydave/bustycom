// kind = "pass"
// stdout = "up 43888 \u13a0 1 5024\nup 5112 \u13f0 1 5104\nlo 5024 \uab70 1 43888\nlo 5104 \u13f8 1 5112\nlo 5117 \u13fd 1 5117\n"
// exit = 0
//
// Cherokee's lowercase letters live in a separate block: U+13A0's
// lowercase is U+AB70, 0x97D0 below it, and U+13F0's pairs stay inside
// the main block. An offset table gets one of the two wrong.
//
// Red on master's bustc, which printed the input back for
// 4 of these 5 rows.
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
    upper('\u{ab70}');
    upper('\u{13f8}');
    lower('\u{13a0}');
    lower('\u{13f0}');
    lower('\u{13fd}');
}
