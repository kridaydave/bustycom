// kind = "pass"
// stdout = "up 66600 \ud801\udc00 1 66560\nup 66776 \ud801\udcb0 1 66736\nup 68800 \ud803\udc80 1 68736\nup 68976 \ud803\udd50 1 68944\nup 66967 \ud801\udd70 1 66928\nup 71872 \ud806\udca0 1 71840\nup 93792 \ud81b\ude40 1 93760\nup 93883 \ud81b\udea0 1 93856\nup 125218 \ud83a\udd00 1 125184\nlo 66560 \ud801\udc28 1 66600\nlo 66736 \ud801\udcd8 1 66776\nlo 68736 \ud803\udcc0 1 68800\nlo 68944 \ud803\udd70 1 68976\nlo 66928 \ud801\udd97 1 66967\nlo 71840 \ud806\udcc0 1 71872\nlo 93760 \ud81b\ude60 1 93792\nlo 93856 \ud81b\udebb 1 93883\nlo 125184 \ud83a\udd22 1 125218\n"
// exit = 0
//
// Every cased script above the BMP: Deseret, Osage, Old Hungarian,
// Garay, Vithkuqi, Warang Citi, Medefaidrin, Beria Erfe and Adlam. Each
// pairs an uppercase block with a lowercase one 0x28 or 0x20 above it,
// which is the shape a range rule would have had to guess per script.
//
// Red on master's bustc, which printed the input back for
// 18 of these 18 rows.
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
    upper('\u{10428}');
    upper('\u{104d8}');
    upper('\u{10cc0}');
    upper('\u{10d70}');
    upper('\u{10597}');
    upper('\u{118c0}');
    upper('\u{16e60}');
    upper('\u{16ebb}');
    upper('\u{1e922}');
    lower('\u{10400}');
    lower('\u{104b0}');
    lower('\u{10c80}');
    lower('\u{10d50}');
    lower('\u{10570}');
    lower('\u{118a0}');
    lower('\u{16e40}');
    lower('\u{16ea0}');
    lower('\u{1e900}');
}
