// kind = "pass"
// stdout = "make\nOk(\"q\")\nmake\nErr(\"q\")\nOk(\"b\")\nOk(\"b\")\nafter\n"
// exit = 0
//
// `{:?}` of a temporary `Result` whose payload owns a buffer. The payload is read
// out of the one local the whole value was materialised into; read from the argument
// expression instead, the call that built the `Result` ran once per arm — `make`
// printed twice for one `println!` — and the copy each read took was a second owner
// of the buffer the payload held. The bound form and the borrow are here too, so the
// case says the three shapes agree. **An argument is evaluated once, into one place,
// and the printer borrows it.**
// ---
fn make() -> String {
    println!("make");
    String::from("q")
}

fn ok() -> Result<String, i64> {
    Ok(make())
}

fn bad() -> Result<i64, String> {
    Err(make())
}

fn main() {
    println!("{:?}", ok());
    println!("{:?}", bad());
    let r: Result<String, i64> = Ok(String::from("b"));
    println!("{:?}", r);
    println!("{:?}", &r);
    println!("after");
}
