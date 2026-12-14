// kind = "pass"
// stdout = "up 976 \u0392 1 914\nup 977 \u0398 1 920\nup 1016 \u03f7 1 1015\nup 8017 \u1f59 1 8025\nup 837 \u0399 1 921\nup 995 \u03e2 1 994\nlo 1015 \u03f8 1 1016\nlo 994 \u03e3 1 995\nlo 8025 \u1f51 1 8017\n"
// exit = 0
//
// Greek and Coptic's letters outside the four hand-written blocks, Greek
// Extended's single-offset lowercase letters (the ones beside the
// multi-scalar entries `char_case_expand.rs` pins), and the combining
// ypogegrammeni, whose uppercase is a Greek capital.
//
// Red on master's bustc, which printed the input back for
// 9 of these 9 rows.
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
    upper('\u{3d0}');
    upper('\u{3d1}');
    upper('\u{3f8}');
    upper('\u{1f51}');
    upper('\u{345}');
    upper('\u{3e3}');
    lower('\u{3f7}');
    lower('\u{3e2}');
    lower('\u{1f59}');
}
