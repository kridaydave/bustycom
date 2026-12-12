// kind = "pass"
// stdout = "\"\\u{1}\"\n\"a\\tb\\nc\\rd\"\n\"q\\\"\\\\t\"\n\"\\0\"\n\"\\u{1f}\\u{7f}\"\n"
// exit = 0
//
// `{:?}` of a `str` escapes the control characters, the quote and the
// backslash, and spells a NUL `\0`.
//
// Every byte here is ASCII, so this pins only the surface a compiled program
// answers today: codegen writes `{:?}` through its own `FMT_WRITE_STR_DEBUG`,
// which escapes bytes. The non-ASCII half of rustc's `escape_debug` — `U+00A0`,
// the space and format separators, the grapheme-extended characters — is not
// reached from source yet, so the end-to-end case for it belongs to the change
// that routes `{:?}` through the runtime's leaf. That leaf's escaping is held
// here instead: `compiler/crates/busty-driver/tests/std_runtime_fmt.rs` compares
// it against rustc at every edge of its table, and the full sweep of all
// 1,112,064 scalar values was run against rustc with no difference.
// ---
fn main() {
    println!("{:?}", "\u{1}");
    println!("{:?}", "a\tb\nc\rd");
    println!("{:?}", "q\"\\t");
    println!("{:?}", "\0");
    println!("{:?}", "\u{1f}\u{7f}");
}
