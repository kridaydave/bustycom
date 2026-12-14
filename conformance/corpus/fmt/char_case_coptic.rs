// kind = "pass"
// stdout = "up 11393 \u2c80 1 11392\nup 11395 \u2c82 1 11394\nlo 11392 \u2c81 1 11393\nlo 11394 \u2c83 1 11395\n"
// exit = 0
//
// Coptic: 53 pairs alternating one apart, none of them in the floor's
// blocks. `Ⲁ`.to_lowercase() printed `Ⲁ`.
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
    upper('\u{2c81}');
    upper('\u{2c83}');
    lower('\u{2c80}');
    lower('\u{2c82}');
}
