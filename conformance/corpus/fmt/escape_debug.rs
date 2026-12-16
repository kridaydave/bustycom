// kind = "pass"
// stdout = "a\\nq\\\"t\\tz\\\\\\'é\\u{a0}\\0\na\\nq\\\"t\\tz\\\\\\'é\\u{a0}\\0\n\\u{301}x\n\\'\nab\n1 97\n2 92\n3 110\n4 98\n"
// exit = 0
//
// `str::escape_debug` is the escaped form of a text *without* the quotes `Debug
// for str` writes, and its escape set is not that impl's: the single quote is
// escaped here where `{:?}` prints it. Both halves are pinned below, `'` against
// the `"` above it and a combined `e` beside them.
//
// What this case does not pin is the other difference between the two sets: a
// grapheme-extended scalar (`U+0301`) is escaped by `str::escape_debug` only
// when it opens the text in the rustc this tree pins, and escaped wherever it
// sits by older releases. A case that printed one in a later position would be
// a case whose declared bytes depend on which rustc built the runner, so this
// one puts that scalar first, where every release agrees, and leaves the
// later-position half to the runtime's own table.
//
// `anyhow` reaches this value through `impl Write for Quoted`, whose body is
// `Display::fmt(&s.escape_debug(), self.0)` (`src/context.rs`), which is why the
// `Display` impl is part of this unit and not a second spelling of it.
//
// The escape table is the runtime's (`BUSTY_ESCAPED_RANGES` plus
// `BUSTY_GRAPHEME_EXTENDED`, the runs `{:?}` and `escape_debug` disagree
// about), so `debug_str_escapes.rs` and this case read one table at every edge.
// ---
fn main() {
    let text = "a\nq\"t\tz\\'\u{e9}\u{a0}\0";
    let mut escaped = String::new();
    for c in text.escape_debug() {
        escaped.push(c);
    }
    println!("{}", escaped);
    println!("{}", text.escape_debug());
    println!("{}", "\u{301}x".escape_debug());
    println!("{}", "'".escape_debug());
    println!("{}", "ab".escape_debug());
    let mut count = 0;
    for c in "a\nb".escape_debug() {
        count = count + 1;
        println!("{} {}", count, c as u32);
    }
}
