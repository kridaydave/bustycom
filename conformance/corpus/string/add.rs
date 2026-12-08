// kind = "pass"
// stdout = "start-end\np:4!\nstart-end:9\n"
// exit = 0
//
// `String + &str` — rustc's `Add<&str> for String`, which takes the left side by value and grows its buffer — beside a `&String` read as its `&str` view.
// ---
fn piece(prefix: &str, n: i64) -> String {
    let mut out = String::from(prefix);
    out.push_str(":");
    let digits = "0123456789";
    for c in digits.chars() {
        if c as u32 == n as u32 + 48 {
            out.push(c);
            break;
        }
    }
    out
}

fn main() {
    let a = String::from("start");
    let b = a + "-end";
    println!("{}", b);
    let c = piece("p", 4) + "!";
    println!("{}", c);
    let d = piece(&b, 9);
    println!("{}", d);
}
