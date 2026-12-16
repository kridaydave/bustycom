// Result with `?`, a mapped error, and a match over the outcome.
fn parse_pair(s: &str) -> Result<(i32, i32), String> {
    let mut parts = s.split(',');
    let a: i32 = parts.next().unwrap_or("").parse().map_err(|_| String::from("a"))?;
    let b: i32 = parts.next().unwrap_or("").parse().map_err(|_| String::from("b"))?;
    Ok((a, b))
}

fn main() {
    println!("{:?}", parse_pair("1,2"));
    match parse_pair("x,2") {
        Ok((a, b)) => println!("{} {}", a, b),
        Err(e) => println!("err {}", e),
    }
    let n: Result<i32, &str> = Ok(5);
    println!("{}", n.unwrap_or(0));
}
