// kind = "pass"
// stdout = "Err(\"no\")\nOk(7)\nSome(5)\nNone\n"
// exit = 0
// ---
fn parse(s: &str) -> Result<i64, &str> {
    if s == "bad" { Err("no") } else { Ok(7) }
}
fn main() {
    println!("{:?}", parse("bad"));
    println!("{:?}", parse("ok"));
    let o: Option<i64> = Some(5);
    println!("{:?}", o);
    let n: Option<i64> = None;
    println!("{:?}", n);
}
