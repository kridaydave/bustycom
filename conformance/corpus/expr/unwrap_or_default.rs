// kind = "pass"
// stdout = "false true\n0 -7\n0 0 []\n0 5\n0\n"
// exit = 0
// ---
// `Option::unwrap_or_default()` and `Result::unwrap_or_default()`: the payload
// where there is one, `T::default()` otherwise. The default is a value rather
// than a body, so both arms cost the same and a `Some` reads nothing it did not
// already hold. Each builtin payload answers the value `Default` gives it:
// `false`, `0`, `0.0`, the empty `&str`, and `'\0'`.
fn main() {
    let none: Option<bool> = None;
    let some: Option<bool> = Some(true);
    println!("{} {}", none.unwrap_or_default(), some.unwrap_or_default());
    let n: Option<i32> = None;
    let s: Option<i32> = Some(-7);
    println!("{} {}", n.unwrap_or_default(), s.unwrap_or_default());
    let u: Option<u8> = None;
    let f: Option<f64> = None;
    let t: Option<&str> = None;
    println!("{} {} [{}]", u.unwrap_or_default(), f.unwrap_or_default(), t.unwrap_or_default());
    let e: Result<i32, &str> = Err("boom");
    let o: Result<i32, &str> = Ok(5);
    println!("{} {}", e.unwrap_or_default(), o.unwrap_or_default());
    let c: Option<char> = None;
    println!("{}", c.unwrap_or_default() as u32);
}
