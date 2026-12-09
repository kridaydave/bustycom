// Two `&str`s are ordered by their bytes: rustc's `str` is `Ord` over the bytes
// `memcmp` reads, so a difference inside the shorter string decides first, and a
// tie there is the shorter one first. `StrCmp` answers that order as `-1`, `0` or
// `1` and `<`, `<=`, `>`, `>=` compare it against zero — no locale, no collation.
//
// The same order is what `#[derive(PartialOrd, Ord)]` writes for a `&str` field:
// the order of a reference is its pointee's.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Word<'a> {
    text: &'a str,
}

fn main() {
    // A difference past the bytes both share.
    println!("{}", "abc" < "abd");
    // The shorter one first when every shared byte is equal.
    println!("{}", "ab" < "abc");
    println!("{}", "abc" < "ab");
    // Empty against non-empty, both ways.
    println!("{}", "" < "a");
    println!("{}", "a" < "");
    println!("{}", "" < "");
    // Differing only past the shorter length: `"abz"` and `"ab"` share two bytes.
    println!("{}", "ab" < "abz");
    println!("{}", "abz" > "ab");
    // The whole family on equal strings.
    println!("{} {} {} {}", "abc" <= "abc", "abc" >= "abc", "abc" > "abc", "abc" < "abc");

    let one = Word { text: "ab" };
    let two = Word { text: "abc" };
    println!("{} {}", one < two, two < one);
    println!("{}", one == Word { text: "ab" });
}
