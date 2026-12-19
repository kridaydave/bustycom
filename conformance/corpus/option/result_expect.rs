// kind = "pass"
// stdout = "4\n5\n9\n()\nok-text\n12\n"
// exit = 0
//
// `Result::expect`: the `Ok` payload, on the six spellings a caller writes. The
// wall this case answers was `quote` 1.0.47's `s.parse::<TokenStream>().expect(…)`
// refused with `no method named `expect` found for enum `Result`` on a program
// with no dependency at all, so the shapes here are the ones a body reaches the
// method through rather than a survey of its arms: an answer typed by a `let`
// annotation, an answer whose type comes from a return position (`tail`), an
// answer that is itself `?`-terminated (`nested`), a `()` payload, a `String`
// error type nobody panics on, and the inferred `parse` — `"12".parse().expect(…)`
// with no turbofish, which is the spelling the `quote` line takes from its own
// binding.
//
// The refusals either side of it are in the driver's own test rather than here:
// an `Err` panics (the panic's text is not compared, only the status), and an
// error type without a `Debug` is refused by the bound.
// ---
#[derive(Debug)]
struct E;

fn ok8() -> Result<u8, E> {
    Ok(4)
}

fn tail() -> u8 {
    let n = ok8().expect("tail failed");
    n + 1
}

fn nested() -> Result<u8, E> {
    let inner: Result<Result<u8, E>, E> = Ok(Ok(5));
    let n = inner.expect("outer")?;
    let m = ok8()?;
    Ok(n + m)
}

fn main() {
    let n: u8 = ok8().expect("x");
    println!("{}", n);
    println!("{}", tail());
    println!("{}", nested().unwrap());
    let unit: Result<(), E> = Ok(());
    println!("{:?}", unit.expect("unit failed"));
    let named: Result<&str, String> = Ok("ok-text");
    println!("{}", named.expect("y"));
    let digits: u32 = "12".parse().expect("invalid token stream");
    println!("{}", digits);
}
