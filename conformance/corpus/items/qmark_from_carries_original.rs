// kind = "pass"
// stdout = "mid ok 13\nmid err mid 71 from low / Mid { code: 71, hop: \"low\" }\nclo ok 110\nclo err mid 71 from low / Mid { code: 71, hop: \"low\" }\nhigh ok 26\nhigh err high 712 at low / High { code: 712, at: \"low\" }\n"
// exit = 0
// ---
// `?` converting one local error into another through a hand-written `From`, in a
// function returning `Result<_, E>` and in a closure that writes the same return
// type, with the original error carried through the conversion rather than
// replaced by it.
//
// The numbers are what makes the carry visible: `Low { code: 7 }` becomes
// `Mid { code: 71, hop: "low" }` and then `High { code: 712, at: "low" }`, each
// `from` reading the previous value's own field. A build that inserted no
// conversion refuses this program (`Low` where `Mid` is returned), which a
// `kind = "pass"` case counts as a failure; one that inserted a conversion but
// built a default answer prints a code off by the arithmetic; one that answered
// `high`'s site without reading what `mid` produced prints a `high` line that is
// not the `mid` line's ten-fold successor. `mid` holds two sites and `high` one,
// so the chain makes each conversion read what the previous one produced.
// `Debug` is printed beside `Display` on the error arms so the carried field is
// read twice, through both impls.
//
// The closure arm is the same conversion with the return type written by the
// source. Without that annotation the residual is still open when the body's `?`
// is read, and a closure whose return type is settled from a caller's
// `Fn(i64) -> Result<_, _>` bound refuses today whatever its error types are —
// a different wall from this one, so this case writes the type.
use std::fmt;

#[derive(Debug)]
struct Low {
    code: u16,
}

#[derive(Debug)]
struct Mid {
    code: u16,
    hop: &'static str,
}

#[derive(Debug)]
struct High {
    code: u16,
    at: &'static str,
}

impl fmt::Display for Low {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "low {}", self.code)
    }
}

impl fmt::Display for Mid {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "mid {} from {}", self.code, self.hop)
    }
}

impl fmt::Display for High {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "high {} at {}", self.code, self.at)
    }
}

impl From<Low> for Mid {
    fn from(low: Low) -> Mid {
        Mid { code: low.code * 10 + 1, hop: "low" }
    }
}

impl From<Mid> for High {
    fn from(mid: Mid) -> High {
        High { code: mid.code * 10 + 2, at: mid.hop }
    }
}

fn low(n: i64) -> Result<i64, Low> {
    if n < 0 {
        return Err(Low { code: 7 });
    }
    Ok(n * 2)
}

fn mid(n: i64) -> Result<i64, Mid> {
    let a = low(n)?;
    let b = low(a)?;
    Ok(b + 1)
}

fn high(n: i64) -> Result<i64, High> {
    let v = mid(n)?;
    Ok(v * 2)
}

fn main() {
    match mid(3) {
        Ok(v) => println!("mid ok {}", v),
        Err(e) => println!("mid err {}", e),
    }
    match mid(-3) {
        Ok(v) => println!("mid ok {}", v),
        Err(e) => println!("mid err {} / {:?}", e, e),
    }
    let lifted = |n: i64| -> Result<i64, Mid> {
        let a = low(n)?;
        Ok(a + 100)
    };
    match lifted(5) {
        Ok(v) => println!("clo ok {}", v),
        Err(e) => println!("clo err {}", e),
    }
    match lifted(-5) {
        Ok(v) => println!("clo ok {}", v),
        Err(e) => println!("clo err {} / {:?}", e, e),
    }
    match high(3) {
        Ok(v) => println!("high ok {}", v),
        Err(e) => println!("high err {}", e),
    }
    match high(-3) {
        Ok(v) => println!("high ok {}", v),
        Err(e) => println!("high err {} / {:?}", e, e),
    }
}
