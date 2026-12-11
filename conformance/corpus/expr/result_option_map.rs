// kind = "pass"
// stdout = "14\ntrue\n6\n"
// exit = 0
// ---
fn parse(s: &str) -> Result<i64, &str> {
    if s == "bad" { Err("no") } else { Ok(7) }
}
fn main() {
    match parse("ok").map(|x| x * 2) { Ok(v) => println!("{}", v), Err(e) => println!("e={}", e) }
    println!("{}", parse("bad").map_err(|e| e.len()).is_err());
    let o: Option<i64> = Some(5);
    println!("{}", o.map(|x| x + 1).unwrap_or(0));
}
