// kind = "pass"
// stdout = "ok 13\nerr failure 7\nreported\n"
// exit = 0
//
// `Result` nameable without an import, `Ok`/`Err` as its constructors, and `?` propagating a crate's own error type through two calls.
// ---
struct Failure {
    code: u8,
}

impl core::fmt::Display for Failure {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "failure {}", self.code as i64);
        Ok(())
    }
}

fn step(n: i64) -> Result<i64, Failure> {
    if n < 0 {
        return Err(Failure { code: 7 });
    }
    Ok(n * 2)
}

fn run(n: i64) -> Result<i64, Failure> {
    let doubled = step(n)?;
    let tripled = step(doubled)?;
    Ok(tripled + 1)
}

fn main() {
    match run(3) {
        Ok(v) => println!("ok {}", v),
        Err(e) => println!("err {}", e),
    }
    match run(-1) {
        Ok(v) => println!("ok {}", v),
        Err(e) => println!("err {}", e),
    }
    if run(-1).is_err() {
        println!("reported");
    }
}
