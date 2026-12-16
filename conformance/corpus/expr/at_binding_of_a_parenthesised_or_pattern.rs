// kind = "pass"
// stdout = "lower 'a'\nbreak '\\r'\nbreak '\\n'\nplain 'B'\nbreak '\\n'\nbreaks 3\nblank '\\t'\nnow '\\n'\n"
// exit = 0
//
// `ch @ ('\n' | '\r')`: a name bound beside a parenthesised or-pattern. This is
// `proc-macro2`'s own shape at `src/parse.rs:400`, where the whole value is bound
// to `ch` and the same value is matched against the two characters.
//
// The sub-pattern is a pattern like any other: `('\n' | '\r')` is parentheses
// around an or-pattern, and the `@` reads it through the same parse a `match`
// arm's pattern takes. The row is therefore not only the two alternatives — the
// range `('a'..='z')` beside them is a second sub-pattern shape, and the `mut`
// arm below binds the whole value as an ordinary mutable name.
//
// Writing to `blank` after it is bound is the direction that must keep working:
// the name holds the matched value, not a copy of one alternative of it.
// ---
fn scan(text: &str) -> i64 {
    let mut count = 0;
    for ch in text.chars() {
        match ch {
            ws @ ('\n' | '\r') => {
                println!("break {:?}", ws);
                count += 1;
            }
            plain @ ('a'..='z') => println!("lower {:?}", plain),
            other => println!("plain {:?}", other),
        }
    }
    count
}

fn main() {
    let breaks = scan("a\r\nB\n");
    println!("breaks {}", breaks);

    let letter = '\t';
    match letter {
        mut blank @ (' ' | '\t') => {
            println!("blank {:?}", blank);
            blank = '\n';
            println!("now {:?}", blank);
        }
        _ => println!("not blank"),
    }
}
