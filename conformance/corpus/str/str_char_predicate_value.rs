// kind = "pass"
// stdout = "true\ntrue\ntrue\ntrue\n"
// exit = 0
//
// A `char` class predicate in *value* position: `s.contains(char::is_whitespace)`
// is how a Rust text crate spells "contains a character of this class", and it is
// `util/escape.rs:8` of clap_builder 4.6.10 verbatim.
//
// A function value here is a function item, and a primitive's associated function
// had no item at all: the checker answered the method form (`c.is_whitespace()`)
// from a range table and the associated-function form was `E0599 no associated
// function or constant named `is_whitespace` for type `char``. Each class is now a
// function in the demand-spliced `core::char_pred` module — the fragment that
// already carries `len_utf8`, `len_utf16` and `to_digit` — so `char::is_whitespace`
// is a function item a program can call or carry, and `str::contains` takes it as
// a predicate pattern.
//
// The ranges are the checker's own table, so a call and a value answer alike. The
// ASCII classes are declared `&self` by rustc and take `&char` here for the same
// reason.
// ---
fn main() {
    let s = " a\tb\n";
    println!("{}", s.contains(char::is_whitespace));
    println!("{}", s.contains(char::is_control));
    println!("{}", s.starts_with(char::is_whitespace));
    println!("{}", "7x".starts_with(char::is_alphanumeric));
}
