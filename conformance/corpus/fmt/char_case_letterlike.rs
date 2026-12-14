// kind = "pass"
// stdout = "up 8526 \u2132 1 8498\nup 9424 \u24b6 1 9398\nlo 8486 \u03c9 1 969\nlo 8490 k 1 107\nlo 8491 \u00e5 1 229\nlo 8555 \u217b 1 8571\nlo 9398 \u24d0 1 9424\n"
// exit = 0
//
// Letters that are not letters: the ohm sign, the Kelvin sign, the
// angstrom sign and `ⅎ` (U+214E) case map to Greek, ASCII and Latin-1
// letters; the Roman numerals and the circled Latin letters case map
// inside their own blocks. Each is a single-scalar mapping with no
// block rule behind it.
//
// Red on master's bustc, which printed the input back for
// 7 of these 7 rows.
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
    upper('\u{214e}');
    upper('\u{24d0}');
    lower('\u{2126}');
    lower('\u{212a}');
    lower('\u{212b}');
    lower('\u{216b}');
    lower('\u{24b6}');
}
