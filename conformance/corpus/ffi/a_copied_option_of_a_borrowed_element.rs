// kind = "pass"
// stdout = "Some(\"a\")\nSome(\"a\")\nSome(\"yz\")\nSome(\"x\")\nNone\n3\nSome(7)\nSome(\"hi\")\n5 1\n"
// exit = 0
// ---
// `copied` (and `cloned`) on an option whose item is itself a borrow answers
// `Option<&T>`, which this build spells the niche'd way — the tag in the data
// word of the reference. `Vec<&OsStr>::first()` is `Option<&&OsStr>`, so
// `.copied()` is the reported program: `clap_builder`'s iterator over
// `Vec<&OsStr>` items. The answer used to be built as the tagged
// `Option<{ref}>` instead, a second spelling of one type, and every annotated
// program was `E0308` (`expected Option<&{struct}>, found Option<&OsStr>`).
//
// The rows are rustc's bytes: the annotated and the inferred spelling;
// `last`; `cloned` on a `Copy` item; an empty vector's `None`; the same for a
// struct reference and a number reference (`Option<&Item>`, `Option<&u8>`);
// the `&str` item that already answered; and `pop`, the element read that was
// never wrong.
use std::ffi::OsStr;

struct Item {
    n: i32,
}

fn main() {
    let words: Vec<&OsStr> = vec![OsStr::new("a")];
    let first: Option<&OsStr> = words.first().copied();
    println!("{:?}", first);
    let bare = words.first().copied();
    println!("{:?}", bare);
    let two: Vec<&OsStr> = vec![OsStr::new("x"), OsStr::new("yz")];
    let last: Option<&OsStr> = two.last().copied();
    println!("{:?}", last);
    let cloned: Option<&OsStr> = two.first().cloned();
    println!("{:?}", cloned);
    let empty: Vec<&OsStr> = Vec::new();
    let none: Option<&OsStr> = empty.first().copied();
    println!("{:?}", none);
    let items: Vec<&Item> = vec![&Item { n: 3 }];
    let item: Option<&Item> = items.first().copied();
    println!("{}", item.map(|i| i.n).unwrap_or(0));
    let nums: Vec<&u8> = vec![&7u8];
    let num: Option<&u8> = nums.first().copied();
    println!("{:?}", num);
    let texts: Vec<&str> = vec!["hi"];
    let text: Option<&str> = texts.first().copied();
    println!("{:?}", text);
    let mut more: Vec<&Item> = vec![&Item { n: 4 }, &Item { n: 5 }];
    let popped: Option<&Item> = more.pop();
    println!("{} {}", popped.map(|i| i.n).unwrap_or(0), more.len());
}
