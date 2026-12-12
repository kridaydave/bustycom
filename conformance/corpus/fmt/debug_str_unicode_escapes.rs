// kind = "pass"
// stdout = "\"nbsp:\\u{a0}\"\n\"zwsp:\\u{200b}\"\n\"comb:e\\u{301}\"\n\"\u00e9 \u65e5 raw\"\n\"\\u{a0}\\u{200b}e\\u{301}\"\n\"\\u{a0}\"\n[\"\\u{a0}\", \"plain\"]\n\"\\u{a0}\"\n\"\"\n\"tab\\there\\nnl\\rcr \\\"q\\\" \\\\ \\0\\u{1f}\\u{7f}\"\n"
// exit = 0
//
// `Debug` of a string escapes by DECODED SCALAR, not by byte: U+00A0, U+200B and
// a combining `e` + U+0301 are written as escapes, while `é` and `日` stay raw.
//
// Before this change the shipped `{:?}` path escaped bytes only, so a non-ASCII
// string printed its raw UTF-8 where rustc prints an escape — `"\u{a0}"` came
// out as those two bytes inside quotes. `busty_fmt_write_str_debug` now calls the
// runtime leaf `busty_fmt_str_spec`, whose escaping is the one checked against
// rustc at every edge of its table and over all 1,112,064 scalar values.
// ---
fn main() {
    println!("{:?}", "nbsp:\u{a0}");
    println!("{:?}", "zwsp:\u{200b}");
    println!("{:?}", "comb:e\u{301}");
    println!("{:?}", "é 日 raw");
    let owned = String::from("\u{a0}\u{200b}e\u{301}");
    println!("{:?}", owned);
    let view: &str = "\u{a0}";
    println!("{:?}", view);
    let parts = vec!["\u{a0}", "plain"];
    println!("{:?}", parts);
    let formatted = format!("{:?}", "\u{a0}");
    println!("{}", formatted);
    println!("{:?}", "");
    println!("{:?}", "tab\there\nnl\rcr \"q\" \\ \u{0}\u{1f}\u{7f}");
}
