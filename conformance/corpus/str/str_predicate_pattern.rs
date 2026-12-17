// kind = "pass"
// stdout = "true\nfalse\ntrue\ntrue\nfalse\ntrue\ntrue\nfalse\ntrue\n"
// exit = 0
//
// A `char` predicate in the two spellings rustc gives it. `char::is_whitespace(c)`
// is the associated-function form of the class table this build already lowers for
// `c.is_whitespace()`; it used to refuse at the lookup (`E0599 no function or
// associated item named `is_whitespace` for char`) while the method form answered,
// which is the whole of `util/escape.rs:8`'s wall in clap_builder 4.6.10.
//
// `s.contains(pred)` is a *named* predicate where a `Pattern` goes. The position
// built only a closure, so a function item or a `fn(char) -> bool` value refused
// `E0308 expected &str, found fn(char) -> bool` while the closure spelling passed.
// The last line is the pointer spelling, coerced from the item.
//
// The class table is rustc's: `is_whitespace` is Unicode `White_Space` (16 ranges),
// `is_control` is C0 and C1, `is_alphanumeric` is `Alphabetic || Nd`. The ASCII
// classes are *not* part of the call form — rustc declares them `&self`, so
// `char::is_ascii_digit(c)` is a mismatch there too.
// ---
fn is_dash(c: char) -> bool { c == '-' }
fn is_ws(c: char) -> bool { char::is_whitespace(c) }
fn main() {
    let s = " a\tb ";
    println!("{}", char::is_whitespace(' '));
    println!("{}", char::is_whitespace('x'));
    println!("{}", char::is_control('\n'));
    println!("{}", char::is_alphanumeric('7'));
    println!("{}", s.contains(is_dash));
    println!("{}", s.contains(is_ws));
    println!("{}", "--flag".starts_with(is_dash));
    println!("{}", "--flag".ends_with(is_ws));
    let p: fn(char) -> bool = is_dash;
    println!("{}", "x-y".contains(p));
}
