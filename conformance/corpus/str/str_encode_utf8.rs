// kind = "pass"
// stdout = "ascii_min width 1 text \u0000 recoded 1 fold 0\nascii_min buffer 0 238 238 238 tail 238 1\nascii_max width 1 text \u007f recoded 1 fold 127\nascii_max buffer 127 238 238 238 tail 238 1\ntwo_min width 2 text \u0080 recoded 2 fold 128\ntwo_min buffer 194 128 238 238 tail 238 2\ntwo_max width 2 text \u07ff recoded 2 fold 2047\ntwo_max buffer 223 191 238 238 tail 238 2\nthree_min width 3 text \u0800 recoded 3 fold 2048\nthree_min buffer 224 160 128 238 tail 238 3\nthree_mid width 3 text \u20ac recoded 3 fold 8364\nthree_mid buffer 226 130 172 238 tail 238 3\nthree_max width 3 text \uffff recoded 3 fold 65535\nthree_max buffer 239 191 191 238 tail 238 3\nfour_min width 4 text \ud800\udc00 recoded 4 fold 65536\nfour_min buffer 240 144 128 128 tail 0 4\nfour_mid width 4 text \ud83d\ude00 recoded 4 fold 128512\nfour_mid buffer 240 159 152 128 tail 0 4\nfour_max width 4 text \udbff\udfff recoded 4 fold 1114111\nfour_max buffer 244 143 191 191 tail 0 4\n"
// exit = 0
// ---
// `char::encode_utf8`: the scalar's own bytes written at the front of a caller's
// buffer and handed back as a `&mut str` over exactly what was written. Each row
// prints the width, the view's text, a fold over the scalar it decodes back to,
// and the bytes the buffer holds afterwards — the tail past the width is the
// sentinel it started as, because the write is exactly as wide as the encoding.
use std::str::from_utf8;

fn row(name: &str, c: char) {
    let mut buf = [0xEEu8; 4];
    let text = c.encode_utf8(&mut buf);
    let width = text.len();
    let mut fold = 0u32;
    for ch in text.chars() {
        fold = fold * 7 + ch as u32;
    }
    let back = match from_utf8(text.as_bytes()) {
        Ok(again) => again.len(),
        Err(_) => 0,
    };
    println!("{} width {} text {} recoded {} fold {}", name, width, text, back, fold);
    println!(
        "{} buffer {} {} {} {} tail {} {}",
        name,
        buf[0],
        buf[1],
        buf[2],
        buf[3],
        if width < 4 { buf[width] } else { 0 },
        width
    );
}

fn main() {
    row("ascii_min", '\u{0}');
    row("ascii_max", '\u{7f}');
    row("two_min", '\u{80}');
    row("two_max", '\u{7ff}');
    row("three_min", '\u{800}');
    row("three_mid", '\u{20ac}');
    row("three_max", '\u{ffff}');
    row("four_min", '\u{10000}');
    row("four_mid", '\u{1f600}');
    row("four_max", '\u{10ffff}');
}
