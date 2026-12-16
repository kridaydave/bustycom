// kind = "pass"
// stdout = "parsed 42\nerror invalid digit found in string\nsync parsed 7\nsync error invalid digit found in string / ParseIntError { kind: InvalidDigit }\n"
// exit = 0
//
// `?` converting a concrete error into the `Box<dyn Error>` its body returns:
// rustc's desugaring is `Err(From::from(e))`, and the `From` is the standard
// library's blanket `impl<'a, E: Error + 'a> From<E> for Box<dyn Error + 'a>`
// (and its `+ Send + Sync` sibling, which the `sync_width` half reaches). What
// makes the conversion work is that impl in the shipped surface plus the `?`
// operator asking the impl rows for it — the unsizing coercion
// `Box<C> -> Box<dyn Error>` already existed and is pinned by
// `box_dyn_error_provided.rs`, so a build that coerces but has no `From` row
// still refuses every one of these four lines at the `?`.
//
// The text is rustc's own for all four: `42` parses, `4x` prints the sentence
// `Display` gives (`invalid digit found in string`, not the "too large" one), and
// the last line reads both `Display` and `Debug` — `ParseIntError { kind:
// InvalidDigit }` — through the box, which is what a `?` that boxed the wrong
// error or a `Debug` that wrote another kind would print differently.
// ---
use std::error::Error;

fn width(text: &str) -> Result<i64, Box<dyn Error>> {
    let n: i64 = text.parse()?;
    Ok(n)
}

fn sync_width(text: &str) -> Result<i64, Box<dyn Error + Send + Sync>> {
    let n: i64 = text.parse()?;
    Ok(n)
}

fn main() {
    match width("42") {
        Ok(n) => println!("parsed {}", n),
        Err(e) => println!("error {}", e),
    }
    match width("4x") {
        Ok(n) => println!("parsed {}", n),
        Err(e) => println!("error {}", e),
    }
    match sync_width("7") {
        Ok(n) => println!("sync parsed {}", n),
        Err(e) => println!("sync error {}", e),
    }
    match sync_width("x") {
        Ok(n) => println!("sync parsed {}", n),
        Err(e) => println!("sync error {} / {:?}", e, e),
    }
}
