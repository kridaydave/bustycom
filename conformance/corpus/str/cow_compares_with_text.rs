// kind = "pass"
// stdout = "borrowed_eq_literal 1\nliteral_eq_borrowed 1\nborrowed_ne_literal 1\nliteral_ne_borrowed 1\nborrowed_eq_other 0\nowned_eq_literal 1\nliteral_eq_owned 1\nowned_eq_borrowed 0\nowned_ne_borrowed 1\nborrowed_eq_string 1\nstring_eq_borrowed 1\ncow_eq_cow 1\ncow_ne_cow 1\ntemporary_eq 1\nprefix_is_not_equal 0\nempty_eq 1\nbyte_wise 1\nhello\n4\n"
// exit = 0
//
// A `Cow<str>` compared with a `&str`, in both directions, and with a `String`,
// a second `Cow`, and a temporary the call answered.
//
// `Cow` is the one text type this build stores as a tagged pair rather than as a
// byte run, so a comparison has to read the half the value holds before it can
// compare anything: `Cow::Borrowed` names the caller's text, `Cow::Owned` a
// buffer it allocated. Every row prints whether the answer was true, and rows
// that must answer 0 are here so a body that always says yes fails here:
//
//   borrowed_eq_literal / literal_eq_borrowed   `Cow<str> == &str` both ways
//   borrowed_eq_other, prefix_is_not_equal      the same length, and a prefix
//   owned_eq_literal                            the owned half, against a `&str`
//                                                carrying the U+FFFD it lost to
//   owned_eq_borrowed / cow_ne_cow              two different values
//   borrowed_eq_string / string_eq_borrowed     `String` on either side
//   cow_eq_cow                                  the derived `PartialEq`
//   temporary_eq                                `from_utf8_lossy(..) == "hi"`,
//                                                a `Cow` with no place of its own
//   byte_wise                                   two bytes of `é`, not the char
//
// A refusal is not the answer either: rustc compiles this and prints what the
// header records, so a build that refuses the comparison fails the case by name.
// ---
use std::borrow::Cow;

fn truth(name: &str, value: bool) {
    println!("{} {}", name, value as i32);
}

fn main() {
    let borrowed: Cow<str> = Cow::Borrowed("hello");
    let owned: Cow<str> = String::from_utf8_lossy(&[0x41, 0xFF]);
    let text = String::from("hello");
    let copy = borrowed.clone();

    truth("borrowed_eq_literal", borrowed == "hello");
    truth("literal_eq_borrowed", "hello" == borrowed);
    truth("borrowed_ne_literal", borrowed != "hell");
    truth("literal_ne_borrowed", "hell" != borrowed);
    truth("borrowed_eq_other", borrowed == "hell");
    truth("owned_eq_literal", owned == "A\u{FFFD}");
    truth("literal_eq_owned", "A\u{FFFD}" == owned);
    truth("owned_eq_borrowed", owned == borrowed);
    truth("owned_ne_borrowed", owned != borrowed);
    truth("borrowed_eq_string", borrowed == text);
    truth("string_eq_borrowed", text == borrowed);
    truth("cow_eq_cow", borrowed == copy);
    truth("cow_ne_cow", borrowed != owned);
    truth("temporary_eq", String::from_utf8_lossy(b"hi") == "hi");
    truth("prefix_is_not_equal", String::from_utf8_lossy(b"hel") == "hello");
    truth("empty_eq", String::from_utf8_lossy(b"") == "");
    truth("byte_wise", String::from_utf8_lossy(b"\xC3\xA9") == "\u{E9}");
    println!("{}", borrowed);
    println!("{}", owned.len());
}
