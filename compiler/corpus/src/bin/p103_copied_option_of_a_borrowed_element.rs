// `Vec<&OsStr>::first().copied()` — an option whose item is itself a borrow, so
// the answer is `Option<&OsStr>`, the niche'd option whose payload is the pair.
// The answer used to be built as the tagged `Option<{ref}>`, a second spelling of
// one type, and the annotated program was `E0308` (`expected Option<&{struct}>,
// found Option<&OsStr>`). The rows cover the annotated and inferred spellings, a
// struct and a number item, `&str` (which already answered), and `pop`.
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
