// kind = "error"
// code = "E0308"
// ---
// `Result::unwrap_or_else` answers the payload's type, so its closure must answer
// that type too: `FnOnce(E) -> T` with `T` the `Ok` payload. A closure answering
// `&str` where the payload is `i64` is rustc's E0308, and the compiler accepted it
// and printed the payload alone.
fn main() {
    let r: Result<i64, &str> = Ok(5);
    let v = r.unwrap_or_else(|_e| "text");
    println!("{}", v);
}
