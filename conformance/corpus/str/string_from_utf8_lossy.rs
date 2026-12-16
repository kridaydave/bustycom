// kind = "pass"
// stdout = "ascii borrowed 2 hi\ntwo borrowed 2 \u00e9\nfour borrowed 4 \ud83d\ude00\ninvalid_lead owned 4 \ufffdA\nbad_second owned 7 \ufffd\ufffd(\nbad_third owned 4 \ufffd(\nbad_fourth owned 4 \ufffd(\noverlong owned 6 \ufffd\ufffd\noverlong_three owned 9 \ufffd\ufffd\ufffd\nsurrogate owned 9 \ufffd\ufffd\ufffd\npast_max owned 12 \ufffd\ufffd\ufffd\ufffd\ncut_two owned 3 \ufffd\ncut_three owned 3 \ufffd\ntail_cut owned 4 A\ufffd\nafter_text owned 5 AB\ufffd\nlone_continuation owned 3 \ufffd\nempty borrowed 0 \n"
// exit = 0
//
// `String::from_utf8_lossy` — the borrowed half on text, and one U+FFFD per
// sequence that is not, which is the half a borrowed-only answer gets wrong.
//
// rustc's rule is `Utf8Error`'s two numbers: `error_len = Some(n)` claims `n`
// bytes for one replacement, and `error_len = None` — the input ended inside a
// sequence that was well-formed so far — claims the rest for one. Every kind of
// invalid sequence gets its own row here, and each row prints the half of the
// `Cow` that answered, so a body that hands back `Cow::Borrowed` of the bytes'
// view passes no row it is wrong on and fails every row it is:
//
//   invalid_lead        bad leading byte            0xFF        -> 1 replacement
//   bad_second/third/fourth  a continuation the lead allows but the range denies
//   overlong, overlong_three   `C0 AF`, `E0 80 AF`   -> 2 and 3 replacements
//   surrogate, past_max      `ED A0 80`, `F4 90 80 80` -> 3 and 4
//   cut_two, cut_three       a truncated tail        -> ONE for the whole tail
//   tail_cut                 text, then a truncated tail at the end
//   after_text, lone_continuation   the error after valid text, and alone
//
// The three borrowed rows are text and must stay `Borrowed` — rustc copies only
// when it has to. `é` and `😀` are here because a walk that counts bytes instead
// of sequences decodes them wrongly and still prints replacement characters.
// ---
use std::borrow::Cow;

fn half(c: &Cow<'_, str>) -> &'static str {
    match c {
        Cow::Borrowed(_) => "borrowed",
        Cow::Owned(_) => "owned",
    }
}

fn show(name: &str, bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    println!("{} {} {} {}", name, half(&text), text.len(), text);
}

fn main() {
    show("ascii", b"hi");
    show("two", "é".as_bytes());
    show("four", "😀".as_bytes());
    show("invalid_lead", &[0xFF, 0x41]);
    show("bad_second", &[0xE0, 0x80, 0x28]);
    show("bad_third", &[0xE2, 0x82, 0x28]);
    show("bad_fourth", &[0xF0, 0x9F, 0x98, 0x28]);
    show("overlong", &[0xC0, 0xAF]);
    show("overlong_three", &[0xE0, 0x80, 0xAF]);
    show("surrogate", &[0xED, 0xA0, 0x80]);
    show("past_max", &[0xF4, 0x90, 0x80, 0x80]);
    show("cut_two", &[0xC3]);
    show("cut_three", &[0xE2, 0x82]);
    show("tail_cut", &[0x41, 0xF0, 0x9F, 0x98]);
    show("after_text", &[0x41, 0x42, 0xFF]);
    show("lone_continuation", &[0x80]);
    show("empty", b"");
}
