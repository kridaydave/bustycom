// kind = "pass"
// stdout = "\"abc2def\"\n\"hi there\"\n"
// exit = 0
//
// The crate that fell out of the census, in its own words: `proc-macro2 1.0.107`'s
// `cooked_c_string`, where `backslash_x_nonzero(&mut chars)` and
// `backslash_u(&mut chars)` are written in two arms of the `match` on the escape
// character. rustc compiles the crate; this build refused it at `parse.rs:562` with
// E0499 for one evening, and the census read `12 of 22` for every push since. The
// scanner is kept whole — a `while let`, an inner `match` on `chars.next()`, three
// arms that each borrow `chars` again, and a reassignment of `input` that the borrow
// of the first local must not block — because each of those was a wall behind the
// one the crate stopped at.
// ---
fn backslash_x(chars: &mut std::str::CharIndices) -> bool {
    chars.next().is_some()
}
fn backslash_u(chars: &mut std::str::CharIndices) -> char {
    chars.next().map(|(_, c)| c).unwrap_or('\0')
}
fn cooked(input: &str) -> String {
    let mut input = input;
    let mut chars = input.char_indices();
    let mut out = String::new();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '"' => { input = &input[i + 1..]; out.push('"'); break; }
            '\r' => match chars.next() {
                Some((_, '\n')) => {}
                _ => break,
            },
            '\\' => match chars.next() {
                Some((_, 'x')) => { backslash_x(&mut chars); }
                Some((_, 'n' | 'r' | 't' | '\\' | '\'' | '"')) => {}
                Some((_, 'u')) => {
                    if backslash_u(&mut chars) == '\0' {
                        break;
                    }
                }
                _ => break,
            },
            _ch => { out.push(ch); }
        }
    }
    out
}
fn main() {
    println!("{:?}", cooked("abc\\u42def"));
    println!("{:?}", cooked("hi there"));
}
