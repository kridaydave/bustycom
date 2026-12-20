// kind = "pass"
// stdout = "bad_lead [invalid utf-8 sequence of 1 bytes from index 0] [Utf8Error { valid_up_to: 0, error_len: Some(1) }] up 0 len Some(1)\ncut [incomplete utf-8 byte sequence from index 0] [Utf8Error { valid_up_to: 0, error_len: None }] up 0 len None\ncut_three [incomplete utf-8 byte sequence from index 0] [Utf8Error { valid_up_to: 0, error_len: None }] up 0 len None\nbad_second [invalid utf-8 sequence of 2 bytes from index 0] [Utf8Error { valid_up_to: 0, error_len: Some(2) }] up 0 len Some(2)\nafter_text [invalid utf-8 sequence of 1 bytes from index 5] [Utf8Error { valid_up_to: 5, error_len: Some(1) }] up 5 len Some(1)\ndyn [invalid utf-8 sequence of 2 bytes from index 0] source_none true\ndescription [description() is deprecated; use Display]\neq true true true\nne false\nfrom_utf8 [invalid utf-8 sequence of 1 bytes from index 2]\nfrom_utf8_debug [FromUtf8Error { bytes: [111, 107, 195, 40], error: Utf8Error { valid_up_to: 2, error_len: Some(1) } }]\nfrom_utf8_inner [invalid utf-8 sequence of 1 bytes from index 2]\nfrom_utf8_dyn [invalid utf-8 sequence of 1 bytes from index 2] source_none true\ndescription [description() is deprecated; use Display]\n"
// exit = 0
//
// The whole surface a crate reads off `std::str::Utf8Error` and its
// `String::from_utf8` neighbour, because `csv 1.4.0` reads it and stopped at
// `deserializer.rs:700` on `err.fmt(f)`: `Display` in rustc's two sentences
// (how many bytes the offending sequence claimed and where it began, or that
// the input ended inside one), `Debug` over both fields, `Error` through a
// `dyn` with the provided `description` sentence and a `source` that is `None`,
// and the derive set — `Clone`, `Copy`, `PartialEq`, `Eq` — that a crate's own
// `#[derive(Clone, Debug, Eq, PartialEq)]` error enum carries.
//
// Each line is a value the surface can get wrong without failing any other row:
// `Some(2)` is the length claim the brief's simplest shape (`0xff`, one byte)
// never shows, so a `Display` that hard-codes `1` prints the right sentence on
// `bad_lead` and the wrong one on `bad_second`; `after_text` moves the index off
// zero; `cut`/`cut_three` are the incomplete half, which a `Display` keyed on
// `error_len` being present at all would miss. The two `eq` lines are the pair
// rustc's derive compares, `(valid_up_to, error_len)`: `a` and `d` come from
// different bytes and are equal, and `e` shares an index with `a` and is not.
//
// `description` prints rustc's deprecation sentence and not an error's own text,
// which is a fact about the trait's provided method and the one thing here that
// would read as "right" if it were wrong: a build that wrote a sentence for it
// would print valid-looking prose no caller asked for.
// ---
use std::error::Error;

fn show(name: &str, bytes: &[u8]) {
    let error = std::str::from_utf8(bytes).unwrap_err();
    println!(
        "{} [{}] [{:?}] up {} len {:?}",
        name,
        error,
        error,
        error.valid_up_to(),
        error.error_len()
    );
}

#[allow(deprecated)]
fn describe(error: &dyn Error) {
    println!("description [{}]", error.description());
}

fn main() {
    show("bad_lead", &[0xff]);
    show("cut", &[0xc3]);
    show("cut_three", &[0xe2, 0x82]);
    show("bad_second", &[0xe2, 0x82, 0x28]);
    show("after_text", b"hello\xff");

    let error = std::str::from_utf8(&[0xe2, 0x82, 0x28]).unwrap_err();
    let object: &dyn Error = &error;
    println!("dyn [{}] source_none {}", object, object.source().is_none());
    describe(object);

    let a = std::str::from_utf8(&[0xff]).unwrap_err();
    let b = a;
    let c = a.clone();
    let d = std::str::from_utf8(&[0xfe]).unwrap_err();
    let e = std::str::from_utf8(&[0xc3]).unwrap_err();
    println!("eq {} {} {}", a == b, a == c, a == d);
    println!("ne {}", a == e);

    let bytes = String::from_utf8(vec![b'o', b'k', 0xc3, 0x28]).unwrap_err();
    println!("from_utf8 [{}]", bytes);
    println!("from_utf8_debug [{:?}]", bytes);
    println!("from_utf8_inner [{}]", bytes.utf8_error());
    let bytes_object: &dyn Error = &bytes;
    println!("from_utf8_dyn [{}] source_none {}", bytes_object, bytes_object.source().is_none());
    describe(bytes_object);
}
