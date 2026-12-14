// kind = "refuse"
// stdout = "big\nmedium\nsmall\nnone\n"
// exit = 0
// code = "BUSTY002"
// phrase = "a `match` arm with a guard"
// ---
// A guard on an `Option` arm, which is how clap_lex classifies a short-option
// cluster (`Some(c) if c.is_ascii_digit() => …`) and how every parser crate writes
// its precedence table. rustc prints `big medium small none`; this build declines
// the guard itself, before the arms are lowered, so the refusal names the guard and
// not the match.
fn bucket(level: Option<i64>) -> &'static str {
    match level {
        Some(n) if n > 100 => "big",
        Some(n) if n > 10 => "medium",
        Some(n) => "small",
        None => "none",
    }
}

fn main() {
    let levels = [Some(500), Some(50), Some(5), None];
    for level in levels {
        println!("{}", bucket(level));
    }
}
