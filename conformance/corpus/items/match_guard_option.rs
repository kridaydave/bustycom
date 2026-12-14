// kind = "pass"
// stdout = "big\nmedium\nsmall\nnone\n"
// exit = 0
// ---
// A guard on an `Option` arm, which is how clap_lex classifies a short-option
// cluster (`Some(c) if c.is_ascii_digit() => …`) and how every parser crate writes
// its precedence table. Three guarded arms in a row are three separate tests over
// the same binding: each arm's guard reads the `n` its own pattern bound, and a
// false answer moves on to the next arm rather than out of the match.
fn bucket(level: Option<i64>) -> &'static str {
    match level {
        Some(n) if n > 100 => "big",
        Some(n) if n > 10 => "medium",
        Some(n) => "small",
        None => "none",
    }
}

fn main() {
    println!("{}", bucket(Some(500)));
    println!("{}", bucket(Some(50)));
    println!("{}", bucket(Some(5)));
    println!("{}", bucket(None));
}
