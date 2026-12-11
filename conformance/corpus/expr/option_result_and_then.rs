// kind = "pass"
// stdout = "Some(6)\n3\nOk(3)\nNone\nErr(9)\nOk(5)\n4\nErr(\"x\")\n7\n"
// exit = 0
// ---
fn main() {
    let o: Option<i64> = Some(3);
    println!("{:?}", o.and_then(|x| Some(x * 2)));
    println!("{}", o.unwrap_or_else(|| 9));
    println!("{:?}", o.ok_or(5));
    let n: Option<i64> = None;
    println!("{:?}", n.and_then(|x: i64| Some(x * 2)));
    println!("{:?}", n.ok_or(9));
    let r: Result<i64, &str> = Ok(4);
    println!("{:?}", r.and_then(|x| Ok(x + 1)));
    println!("{}", r.unwrap_or_else(|_err| 7));
    let e: Result<i64, &str> = Err("x");
    println!("{:?}", e.and_then(|x| Ok(x)));
    println!("{}", e.unwrap_or_else(|_err| 7));
}
