// kind = "pass"
// stdout = "true true true\nfalse false\n"
// exit = 0
//
// A `char` as a `str` pattern: `starts_with`, `ends_with` and `contains` take one,
// and `proc-macro2` tests a first byte that way (`rest.starts_with(ch)` in
// `src/parse.rs:34`). A `char` is a scalar, so it is encoded to its UTF-8 bytes and
// the byte-wise test runs over them — `'é'` is a two-byte pattern, not a mismatch —
// and a variable is the same test as a literal. rustc prints these two lines.
// ---
fn starts_with_char(rest: &str, ch: char) -> bool {
    rest.starts_with(ch)
}

fn ends_with_char(rest: &str, ch: char) -> bool {
    rest.ends_with(ch)
}

fn holds_char(rest: &str, ch: char) -> bool {
    rest.contains(ch)
}

fn main() {
    let text = "héllo";
    let first = 'h';
    let accent = 'é';
    let last = 'o';
    let absent = 'z';
    println!("{} {} {}", starts_with_char(text, first), holds_char(text, accent), ends_with_char(text, last));
    println!("{} {}", starts_with_char(text, absent), holds_char(text, absent));
}
