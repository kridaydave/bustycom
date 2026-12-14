// kind = "pass"
// stdout = "up 4304 \u1c90 1 7312\nup 4349 \u1cbd 1 7357\nup 11520 \u10a0 1 4256\nlo 4256 \u2d00 1 11520\nlo 7312 \u10d0 1 4304\nlo 7359 \u10ff 1 4351\n"
// exit = 0
//
// Three Georgian blocks, and no single offset spans them: Asomtavruli
// U+10A0 lowercases to Nuskhuri U+2D00, Mkhedruli U+10D0 uppercases to
// Mtavruli U+1C90, and Nuskhuri U+2D00 uppercases back to Asomtavruli.
//
// Red on master's bustc, which printed the input back for
// 6 of these 6 rows.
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
    upper('\u{10d0}');
    upper('\u{10fd}');
    upper('\u{2d00}');
    lower('\u{10a0}');
    lower('\u{1c90}');
    lower('\u{1cbf}');
}
