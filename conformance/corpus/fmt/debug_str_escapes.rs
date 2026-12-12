// kind = "pass"
// stdout = "\"\\u{1}\"\n\"a\\tb\\nc\\rd\"\n\"q\\\"\\\\t\"\n\"\\0\"\n\"\\u{1f}\\u{7f}\"\n"
// exit = 0
//
// `{:?}` of a `str` escapes the control characters, the quote and the
// backslash, and spells a NUL `\0`.
//
// Every byte here is ASCII, so this pins the ASCII half of the escaping only:
// `FMT_WRITE_STR_DEBUG` now calls the runtime leaf `busty_fmt_str_spec`, and the
// non-ASCII half of rustc's `escape_debug` — `U+00A0`, the space and format
// separators, the grapheme-extended characters — has its end-to-end case in
// `debug_str_unicode_escapes.rs` beside this one. The leaf's escaping is held by
// `compiler/crates/busty-driver/tests/std_runtime_fmt.rs`, which compares it
// against rustc at every edge of its table, and the full sweep of all 1,112,064
// scalar values was run against rustc with no difference.
// ---
fn main() {
    println!("{:?}", "\u{1}");
    println!("{:?}", "a\tb\nc\rd");
    println!("{:?}", "q\"\\t");
    println!("{:?}", "\0");
    println!("{:?}", "\u{1f}\u{7f}");
}
