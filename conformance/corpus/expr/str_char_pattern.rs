// kind = "pass"
// stdout = "Some(\"3\") None\nSome(\"3\") Some(\"-\")\ntrue true true\n"
// exit = 0
//
// A `char` where rustc's `P: Pattern` position takes one: `strip_prefix`,
// `strip_suffix`, `starts_with`, `ends_with` and `contains` all accepted only a
// `&str` here, so clap_lex's `s.strip_prefix('-')` was a type error. A `char` below
// 0x80 is the one-byte pattern a one-byte `&str` is, and the `&str` spellings
// beside them still answer the same bytes. A wider `char` than ASCII is refused by
// name rather than compared as the wrong number of bytes, the bound `split`'s own
// separator has.
// ---
fn main() {
    let s = "-3";
    println!("{:?} {:?}", s.strip_prefix('-'), s.strip_suffix('d'));
    println!("{:?} {:?}", s.strip_prefix("-"), s.strip_suffix("3"));
    println!("{} {} {}", s.starts_with('-'), s.ends_with('3'), s.contains('-'));
}
