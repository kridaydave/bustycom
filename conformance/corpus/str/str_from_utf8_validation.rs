// kind = "pass"
// stdout = "ascii ok 2 hi\ntwo ok 2 \u00e9\nthree ok 3 \u20ac\nfour ok 4 \ud83d\ude00\nmixed ok 11 a\u00e9\u20ac\ud83d\ude00z\noverlong err at 0 len 1\noverlong_three err at 0 len 1\nsurrogate err at 0 len 1\npast_max err at 0 len 1\nbad_second err at 0 len 1\nbad_third err at 0 len 2\nbad_fourth err at 0 len 3\ncut_two err at 0 incomplete\ncut_three err at 0 incomplete\nlongest ok 4 \udbff\udfff\nafter_text err at 2 len 1\ntail_cut err at 1 incomplete\nlone_continuation err at 0 len 1\nfive_lead err at 0 len 1\nempty ok 0 \n"
// exit = 0
// ---
use std::str::from_utf8;

fn show(name: &str, bytes: &[u8]) {
    match from_utf8(bytes) {
        Ok(text) => println!("{} ok {} {}", name, text.len(), text),
        Err(error) => match error.error_len() {
            Some(len) => println!("{} err at {} len {}", name, error.valid_up_to(), len),
            None => println!("{} err at {} incomplete", name, error.valid_up_to()),
        },
    }
}

fn main() {
    show("ascii", b"hi");
    show("two", "é".as_bytes());
    show("three", "€".as_bytes());
    show("four", "😀".as_bytes());
    show("mixed", "aé€😀z".as_bytes());
    show("overlong", &[0xC0, 0xAF]);
    show("overlong_three", &[0xE0, 0x80, 0xAF]);
    show("surrogate", &[0xED, 0xA0, 0x80]);
    show("past_max", &[0xF4, 0x90, 0x80, 0x80]);
    show("bad_second", &[0xE0, 0x80, 0x28]);
    show("bad_third", &[0xE2, 0x82, 0x28]);
    show("bad_fourth", &[0xF0, 0x9F, 0x98, 0x28]);
    show("cut_two", &[0xC3]);
    show("cut_three", &[0xE2, 0x82]);
    show("longest", &[0xF4, 0x8F, 0xBF, 0xBF]);
    show("after_text", &[0x41, 0x42, 0xFF]);
    show("tail_cut", &[0x41, 0xF0, 0x9F, 0x98]);
    show("lone_continuation", &[0x80]);
    show("five_lead", &[0xF8, 0x88, 0x80, 0x80, 0x80]);
    show("empty", b"");
}
