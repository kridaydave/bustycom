// kind = "pass"
// stdout = "7\n9\nhi\nfallback\n0\n"
// exit = 0
// ---
// `Result::unwrap_or(default)`: the `Ok` payload, or the default value when the
// `Result` is `Err`. The default is an ordinary argument of the payload's type,
// so an owned `String` on either arm is moved in or dropped unused.
fn parse(s: &str) -> Result<i64, &str> {
    if s == "bad" { Err("no") } else { Ok(7) }
}

fn main() {
    println!("{}", parse("ok").unwrap_or(9));
    println!("{}", parse("bad").unwrap_or(9));
    let owned: Result<String, &str> = Ok(String::from("hi"));
    println!("{}", owned.unwrap_or(String::from("fallback")));
    let empty: Result<String, &str> = Err("gone");
    println!("{}", empty.unwrap_or(String::from("fallback")));
    let negative: Result<i64, &str> = Err("x");
    println!("{}", negative.unwrap_or(0));
}
