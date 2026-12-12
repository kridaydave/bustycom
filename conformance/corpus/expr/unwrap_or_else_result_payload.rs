// kind = "pass"
// stdout = "1234605616436508552 hello\n"
// exit = 0
// ---
// `Result::unwrap_or_else` answers the payload's type: `FnOnce(E) -> T` with `T`
// the `Ok` payload, so a closure body of `7` on a `Result<i64, _>` is an i64, not
// the i32 a bare literal defaults to. Taking the type from the closure made the
// payload land in an i32 temporary, and the reader got its low half.
fn main() {
    let r: Result<i64, &str> = Ok(0x1122334455667788);
    let v = r.unwrap_or_else(|_e| 7);
    let s: &str = "hello";
    println!("{} {}", v, s);
}
