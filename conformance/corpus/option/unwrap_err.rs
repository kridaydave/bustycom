// kind = "pass"
// stdout = "42\nnot a number: nope\n[1, 2, 3]\nempty\n"
// exit = 0
//
// `Result::unwrap_err` is `unwrap`'s mirror — the `Err` payload and a panic on
// the `Ok` side — so every payload shape `unwrap` already hands out is here the
// other way round: a `String` the `Err` arm built, a `Vec<u8>` whose three words
// move to the binding, and a `&'static str`. The first line is the same program's
// `Ok` path, because the two methods are one rule read in two directions and a
// build that had only one of them would print half of this.
//
// The refusal direction is `option/unwrap_err_on_an_ok.rs`: rustc panics with
// `called `Result::unwrap_err()` on an `Ok` value`, and this build ends the
// process from the same arm rather than answering the `Ok` payload.
// ---
fn parse(text: &str) -> Result<i32, String> {
    match text.parse::<i32>() {
        Ok(n) => Ok(n),
        Err(_) => Err(format!("not a number: {}", text)),
    }
}

fn main() {
    println!("{}", parse("42").unwrap());
    println!("{}", parse("nope").unwrap_err());
    let owned: Result<Vec<u8>, Vec<u8>> = Err(vec![1, 2, 3]);
    println!("{:?}", owned.unwrap_err());
    let named: Result<(), &'static str> = Err("empty");
    println!("{}", named.unwrap_err());
}
