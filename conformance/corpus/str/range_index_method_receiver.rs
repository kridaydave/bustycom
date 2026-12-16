// kind = "pass"
// stdout = "ab\nbc\n2\n2\nfalse\n3\n2\n2\ntrue\n"
// exit = 0
//
// A range index as a **method receiver**. `s[..2]` is a subslice, not a value —
// `str` has no size — and rustc's method resolution takes the receiver by
// reference, so every line here is `str::name(&s[..n])`. This build answered that
// borrow when it was written (`&s[..n]` compiled) and answered `len`/`is_empty` a
// second way, while every other method on the same expression reached the value
// path and was refused with `a slice that is not borrowed`. `proc-macro2`'s
// `literal()` stands on it: `input.rest[..end].to_string()`.
//
// The two lengths are the row a re-implementation gets wrong: `s[1..]` of a
// four-byte text is 3, `v[1..]` of a three-element vector is 2, and the trimmed
// `s[1..3]` is `bc` rather than `bc ` or `b`.
// ---
fn main() {
    let s = "abcd";
    println!("{}", s[..2].to_string());
    println!("{}", s[1..3].trim());
    println!("{}", s[..2].as_bytes().len());
    println!("{}", s[..2].len());
    println!("{}", s[..2].is_empty());
    println!("{}", s[1..].len());
    let v = vec![7, 8, 9];
    println!("{}", v[1..].len());
    println!("{}", s[..2].chars().count());
    println!("{}", s[1..].starts_with("bc"));
}
