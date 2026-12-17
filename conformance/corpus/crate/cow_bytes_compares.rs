// kind = "pass"
// stdout = "cow_eq_cow 1\ncow_eq_other 0\ncow_ne_other 1\ncow_eq_prefix 0\nempty_eq_empty 1\nempty_eq_text 0\ncow_eq_text 1\ncow_ne_text 1\npart_eq_cow 1\nclone_eq_cow 1\nowned_eq_owned 1\nowned_eq_other 0\nowned_ne_other 1\nowned_eq_prefix 0\nowned_empty_eq_empty 1\nowned_empty_eq_text 0\nowned_eq_text 1\nowned_ne_text 1\nowned_eq_borrowed 1\nborrowed_eq_owned 1\npart_eq_owned 1\nowned_clone_eq_cow 1\nowned_clone_eq_text 1\n"
// exit = 0
//
// A `Cow<[u8]>` compared with another and with the `&[u8]` it views.
//
// The byte form of the comparison `str/cow_compares_with_text.rs` records for
// text: rustc's `PartialEq<Cow<[u8]>> for Cow<[u8]>` and `PartialEq<&[u8]> for
// Cow<[u8]>` are the two impls, and the answer is the byte run whichever half of
// the `Cow` is live. Every form below is built twice -- once through
// `Cow::Borrowed` and once through `Cow::Owned` -- because a `Cow` has two halves
// and a case that builds only one of them proves half the claim:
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
// The `owned_` rows are those pairs again with both `Cow`s holding a `Vec<u8>`
// they own, plus the two cross-half comparisons (`owned_eq_borrowed`,
// `borrowed_eq_owned`) and a clone compared with the text it copies. rustc
// compiles every one of them and prints what the header records, so a build that
// refuses either the owned construction or the comparison fails by name.
// ---
use std::borrow::Cow;

fn truth(name: &str, value: bool) {
    println!("{} {}", name, value as i32);
}

fn main() {
    let hi_text = b"hi";
    let ho_text = b"ho";
    let h_text = b"h";
    let empty_text = b"";
    let el_text = b"el";
    let hello = b"hello";

    let hi: Cow<[u8]> = Cow::Borrowed(hi_text);
    let same: Cow<[u8]> = Cow::Borrowed(hi_text);
    let other: Cow<[u8]> = Cow::Borrowed(ho_text);
    let prefix: Cow<[u8]> = Cow::Borrowed(h_text);
    let empty: Cow<[u8]> = Cow::Borrowed(empty_text);
    let text: &[u8] = hi_text;
    let part: Cow<[u8]> = Cow::Borrowed(&hello[1..3]);
    let el: Cow<[u8]> = Cow::Borrowed(el_text);

    let ohi: Cow<[u8]> = Cow::Owned(Vec::from(&hi_text[..]));
    let osame: Cow<[u8]> = Cow::Owned(Vec::from(&hi_text[..]));
    let oother: Cow<[u8]> = Cow::Owned(Vec::from(&ho_text[..]));
    let oprefix: Cow<[u8]> = Cow::Owned(Vec::from(&h_text[..]));
    let oempty: Cow<[u8]> = Cow::Owned(Vec::from(&empty_text[..]));
    let oel: Cow<[u8]> = Cow::Owned(Vec::from(&el_text[..]));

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

    truth("owned_eq_owned", ohi == osame);
    truth("owned_eq_other", ohi == oother);
    truth("owned_ne_other", ohi != oother);
    truth("owned_eq_prefix", ohi == oprefix);
    truth("owned_empty_eq_empty", oempty == oempty);
    truth("owned_empty_eq_text", oempty == text);
    truth("owned_eq_text", ohi == text);
    truth("owned_ne_text", ohi != prefix);
    truth("owned_eq_borrowed", ohi == hi);
    truth("borrowed_eq_owned", hi == ohi);
    truth("part_eq_owned", part == oel);
    truth("owned_clone_eq_cow", ohi.clone() == ohi);
    truth("owned_clone_eq_text", ohi.clone() == text);
}
