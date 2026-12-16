// kind = "pass"
// stdout = "84\nerror invalid digit found in string\n"
// exit = 0
//
// Two `?` in one body, each converting its own error into the same `Box<dyn
// Error>`: the conversion belongs to the site, not to the body. A `?` that
// remembered the first conversion, or answered the second site with the first
// one's callee, prints a different line here.
//
// The two halves also pin that the lowering survives both outcomes: `84` is the
// success path with both conversions inserted, and the second line is the second
// site's own `Err` boxed and printed through the box.
// ---
use std::error::Error;

fn both(text: &str) -> Result<i64, Box<dyn Error>> {
    let a: i64 = text.parse()?;
    let b: i64 = text.trim().parse()?;
    Ok(a + b)
}

fn main() {
    match both("42") {
        Ok(n) => println!("{}", n),
        Err(e) => println!("error {}", e),
    }
    match both("x") {
        Ok(n) => println!("{}", n),
        Err(e) => println!("error {}", e),
    }
}
