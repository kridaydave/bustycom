// kind = "pass"
// stdout = "nl [\\n] 2\ntab [\\t] 2\nbackslash [\\\\] 2\nsquote [\\'] 2\ndquote [\\\"] 2\nnul [\\0] 2\neacute [\u00e9] 2\nbell [\\u{7}] 5\ncombining [\\u{301}] 7\nlatin1-control [\\u{85}] 6\ndel [\\u{7f}] 6\npua [\\u{e000}] 8\nbuilder ['\\\"\\u{301}'] 11\ncollected [\\t] 2\ndisplay <\\\\>\nsteps [\\.u.{.7.}.]\n"
// exit = 0
//
// `char::escape_debug` is `core::char::EscapeDebug`: one scalar's `Debug` spelling
// as the walk of `char`s it is made of. rustc answers the same bytes for a scalar
// whichever way it is asked, so this case pins the set `proc-macro2`'s
// `Literal::character` reads — the six short escapes (`\n`, `\t`, `\\`, `\'`, `\"`,
// `\0`), a printable non-ASCII scalar that is printed as itself (`é`), a C0 control
// (`U+0007`) and a C1 one (`U+0085`) and DEL as `\u{…}`, a combining mark
// (`U+0301`) escaped where a text's *later* scalar would not be, and a private-use
// scalar that is printable in rustc's table.
//
// Every row prints the escape's byte length beside it, so an answer that is the
// right characters with the wrong bytes still shows. The three consumer shapes are
// pinned too: `String::extend`, `collect::<String>`, `Display`, and the iterator's
// own `next` stepped by hand — `EscapeDebug` is an iterator in a crate that has no
// iterator protocol, and it is what `repr.extend(ch.escape_debug())` absorbs.
// ---
fn shown(c: char) -> String {
    let mut out = String::new();
    out.extend(c.escape_debug());
    out
}

fn row(label: &str, c: char) {
    let text = shown(c);
    println!("{} [{}] {}", label, text, text.len());
}

fn main() {
    row("nl", '\n');
    row("tab", '\t');
    row("backslash", '\\');
    row("squote", '\'');
    row("dquote", '"');
    row("nul", '\0');
    row("eacute", 'é');
    row("bell", '\u{7}');
    row("combining", '\u{301}');
    row("latin1-control", '\u{85}');
    row("del", '\u{7f}');
    row("pua", '\u{e000}');

    let mut builder = String::new();
    builder.push('\'');
    builder.extend('"'.escape_debug());
    builder.extend('\u{301}'.escape_debug());
    builder.push('\'');
    println!("builder [{}] {}", builder, builder.len());

    let collected: String = '\t'.escape_debug().collect();
    println!("collected [{}] {}", collected, collected.len());

    println!("display <{}>", '\\'.escape_debug());

    let mut walk = '\u{7}'.escape_debug();
    let mut steps = String::new();
    while let Some(part) = walk.next() {
        steps.push(part);
        steps.push('.');
    }
    println!("steps [{}]", steps);
}
