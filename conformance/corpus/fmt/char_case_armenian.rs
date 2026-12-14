// kind = "pass"
// stdout = "up 1377 \u0531 1 1329\nup 1414 \u0556 1 1366\nlo 1329 \u0561 1 1377\nlo 1366 \u0586 1 1414\n"
// exit = 0
//
// Armenian: 38 capitals and 38 lowercase letters, one offset apart in a
// block the floor never had, so `Ա`.to_lowercase() printed `Ա`.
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
    upper('\u{561}');
    upper('\u{586}');
    lower('\u{531}');
    lower('\u{556}');
}
