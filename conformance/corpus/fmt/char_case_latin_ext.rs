// kind = "pass"
// stdout = "up 257 \u0100 1 256\nup 592 \u2c6f 1 11375\nup 181 \u039c 1 924\nup 453 \u01c4 1 452\nup 570 \u023a 1 570\nup 43859 \ua7b3 1 42931\nlo 256 \u0101 1 257\nlo 399 \u0259 1 601\nlo 7838 \u00df 1 223\nlo 11375 \u0250 1 592\nlo 570 \u2c65 1 11365\nlo 453 \u01c6 1 454\n"
// exit = 0
//
// Latin Extended-A and -B, the IPA and phonetic letters, Latin Extended
// Additional, -C, -D and -E, and the two Latin-1 scalars (µ, ÿ) whose
// mapping leaves the block. The floor answered identity for all of them
// where rustc maps them, so every row printed its own input back.
// `ẞ` is the pair that argues against an offset rule: its lowercase is
// `ß`, 0x8BF below it, and `Ɐ`'s is a different block entirely.
//
// Red on master's bustc, which printed the input back for
// 11 of these 12 rows.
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
    upper('\u{101}');
    upper('\u{250}');
    upper('\u{b5}');
    upper('\u{1c5}');
    upper('\u{23a}');
    upper('\u{ab53}');
    lower('\u{100}');
    lower('\u{18f}');
    lower('\u{1e9e}');
    lower('\u{2c6f}');
    lower('\u{23a}');
    lower('\u{1c5}');
}
