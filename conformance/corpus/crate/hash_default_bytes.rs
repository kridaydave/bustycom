// kind = "pass"
// stdout = "16156531084128653017\n16156531084128653017\n15340756661910226257\n4952851536318644461\n2206609067086327257\n7816243547633586376\n3176801644189385908\n11885526660542485940\n17769338264016674405\n17716260058262654081\n8880661182590738257\n"
// exit = 0
//
// `DefaultHasher` is rustc's own hasher — SipHash-1-3 keyed with nothing — so the
// value it prints is a number both compilers agree on, and that number pins the
// *bytes* every `Hash` impl feeds it. A hash is not observable across a program
// boundary; what is observable is that a crate hashing a string, a tuple or a
// derived struct mixes the bytes rustc mixes, and a mismatch here is one of the
// two silent failures a hash can have (the other is mixing none at all, which is
// what this build did to a `String` before this case existed: it printed the
// hasher's empty state).
//
// Each line is one convention:
//   1  str: its bytes, then 0xff            `"hello"`
//   2  String: the same, through the view   `String::from("hello")`
//   3  the trailing 0xff is what keeps `"hello"` and `"hello\0"` apart
//   4  u8 mixes one byte                    `1u8`
//   5  u64 mixes eight                      `1u64`
//   6  a tuple mixes its members in order   `(1u8, "ab")`
//   7  and recurses, with no length prefix  `("nested", (2u16, 4u64))`
//   8  `#[derive(Hash)]` mixes each field through its own impl, so a `bool`
//      contributes one byte and a `char` four — rustc's widths, not a widened
//      `write_u64` for every field
//   9  an enum hashes its discriminant and then its payload, as rustc's derive does
//  10  a container mixes its length and then its elements, so a `Vec<u8>` is
//      eight length bytes and one byte per item — not a widened word per item
//  11  and the writer's own `write_u64` is the same eight bytes rustc writes
// ---
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Hash)]
struct Row {
    id: u8,
    live: bool,
    name: String,
    score: u32,
    grade: char,
}

#[derive(Hash)]
struct Batch {
    bytes: Vec<u8>,
    maybe: Option<u8>,
    nums: Vec<u32>,
}

#[derive(Hash)]
enum Tag {
    First(u8),
    Second(u16),
}

fn main() {
    let mut text = DefaultHasher::new();
    "hello".hash(&mut text);
    println!("{}", text.finish());

    let owned = String::from("hello");
    let mut view = DefaultHasher::new();
    owned.hash(&mut view);
    println!("{}", view.finish());

    let mut padded = DefaultHasher::new();
    "hello\0".hash(&mut padded);
    println!("{}", padded.finish());

    let mut byte = DefaultHasher::new();
    1u8.hash(&mut byte);
    println!("{}", byte.finish());

    let mut word = DefaultHasher::new();
    1u64.hash(&mut word);
    println!("{}", word.finish());

    let mut pair = DefaultHasher::new();
    (1u8, "ab").hash(&mut pair);
    println!("{}", pair.finish());

    let mut nested = DefaultHasher::new();
    ("nested", (2u16, 4u64)).hash(&mut nested);
    println!("{}", nested.finish());

    let row = Row { id: 7, live: true, name: String::from("hello"), score: 42, grade: 'x' };
    let mut record = DefaultHasher::new();
    row.hash(&mut record);
    println!("{}", record.finish());

    let tag = Tag::Second(9);
    let mut tagged = DefaultHasher::new();
    tag.hash(&mut tagged);
    println!("{}", tagged.finish());

    let batch = Batch { bytes: vec![1, 2, 3], maybe: Some(4), nums: vec![7, 8] };
    let mut containers = DefaultHasher::new();
    batch.hash(&mut containers);
    println!("{}", containers.finish());

    let mut written = DefaultHasher::new();
    written.write_u64(42);
    println!("{}", written.finish());
}
