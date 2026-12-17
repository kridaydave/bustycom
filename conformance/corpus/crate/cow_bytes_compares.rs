// kind = "pass"
// stdout = "cow_eq_cow 1\ncow_eq_other 0\ncow_ne_other 1\ncow_eq_prefix 0\nempty_eq_empty 1\nempty_eq_text 0\ncow_eq_text 1\ncow_ne_text 1\npart_eq_cow 1\nclone_eq_cow 1\n"
// exit = 0
//
// A `Cow<[u8]>` compared with another and with the `&[u8]` it views.
//
// The byte form of the comparison `str/cow_compares_with_text.rs` records for
// text: rustc's `PartialEq<Cow<[u8]>> for Cow<[u8]>` and `PartialEq<&[u8]> for
// Cow<[u8]>` are the two impls, and the answer is the byte run whichever half of
// the `Cow` is live. Equal, unequal, a prefix, an empty pair and a run taken from
// the middle of a longer array are here so a body that always says yes, or one
// that reads past the length, fails by name:
//
//   cow_eq_cow / cow_eq_other / cow_ne_other   two `Cow`s of bytes
//   cow_eq_prefix                              "hi" against "h": equal length
//                                              and equal bytes are both needed
//   empty_eq_empty / empty_eq_text             an empty run, both sides
//   cow_eq_text / cow_ne_text                  the `&[u8]` it views, both ways
//                                              round on the operator
//   part_eq_cow                                `&hello[1..3]` against "el": a
//                                              run that starts at an offset
//   clone_eq_cow                               the copied variant compares equal
//
// A refusal is not the answer either: rustc compiles this and prints what the
// header records, so a build that refuses the comparison fails the case by name.
// ---
use std::borrow::Cow;

fn truth(name: &str, value: bool) {
    println!("{} {}", name, value as i32);
}

fn main() {
    let hi: Cow<[u8]> = Cow::Borrowed(b"hi");
    let same: Cow<[u8]> = Cow::Borrowed(b"hi");
    let other: Cow<[u8]> = Cow::Borrowed(b"ho");
    let prefix: Cow<[u8]> = Cow::Borrowed(b"h");
    let empty: Cow<[u8]> = Cow::Borrowed(b"");
    let text: &[u8] = b"hi";
    let hello = b"hello";
    let part: Cow<[u8]> = Cow::Borrowed(&hello[1..3]);
    let el: Cow<[u8]> = Cow::Borrowed(b"el");

    truth("cow_eq_cow", hi == same);
    truth("cow_eq_other", hi == other);
    truth("cow_ne_other", hi != other);
    truth("cow_eq_prefix", hi == prefix);
    truth("empty_eq_empty", empty == empty);
    truth("empty_eq_text", empty == text);
    truth("cow_eq_text", hi == text);
    truth("cow_ne_text", hi != prefix);
    truth("part_eq_cow", part == el);
    truth("clone_eq_cow", hi.clone() == same);
}
