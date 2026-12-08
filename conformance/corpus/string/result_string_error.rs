// kind = "pass"
// stdout = "sum 10\nerror: not a digit\nerror: empty\n"
// exit = 0
//
// `?` over a `String` error: a literal `&str` converted once, and the `Err` payload displayed by the caller.
// ---
fn parse_digit(text: &str) -> Result<u8, String> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Err(String::from("empty"));
    }
    let first = bytes[0];
    if first < 48u8 {
        return Err(String::from("not a digit"));
    }
    if first > 57u8 {
        return Err(String::from("not a digit"));
    }
    Ok(first - 48u8)
}

fn total(text: &str) -> Result<u8, String> {
    let a = parse_digit(text)?;
    let b = parse_digit("7")?;
    Ok(a + b)
}

fn main() {
    match total("3") {
        Ok(v) => println!("sum {}", v),
        Err(e) => println!("error: {}", e),
    }
    match total("x") {
        Ok(v) => println!("sum {}", v),
        Err(e) => println!("error: {}", e),
    }
    match total("") {
        Ok(v) => println!("sum {}", v),
        Err(e) => println!("error: {}", e),
    }
}
