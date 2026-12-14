// kind = "pass"
// stdout = "up 1121 \u0460 1 1120\nup 1281 \u0500 1 1280\nup 42561 \ua640 1 42560\nup 7296 \u0412 1 1042\nup 7304 \ua64a 1 42570\nlo 1120 \u0461 1 1121\nlo 1280 \u0501 1 1281\nlo 42560 \ua641 1 42561\nlo 1327 \u052f 1 1327\n"
// exit = 0
//
// Cyrillic's own block had 32 letters mapped and 248 more that were
// not — U+0460 to U+04FF in pairs — plus Cyrillic Supplement (U+0500),
// Cyrillic Extended-B (U+A640) and Extended-C (U+1C80), whose letters map
// back to letters four blocks away rather than by an offset.
//
// Red on master's bustc, which printed the input back for
// 8 of these 9 rows.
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
    upper('\u{461}');
    upper('\u{501}');
    upper('\u{a641}');
    upper('\u{1c80}');
    upper('\u{1c88}');
    lower('\u{460}');
    lower('\u{500}');
    lower('\u{a640}');
    lower('\u{52f}');
}
