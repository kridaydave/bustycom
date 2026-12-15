// kind = "pass"
// stdout = "option value 2\ndrop option local\ndrop option param\nsome 4\ndrop option local\ndrop option param\nnone\nresult value 5\ndrop result local\ndrop result param\nok 6\ndrop result local\ndrop result param\nerr bad\n"
// exit = 0
//
// A `?` that answers `None` or `Err` leaves the function, so the frame it leaves
// runs the same drop sequence as falling off the end: the body's locals newest
// first, then the parameters. The guards are named for the arm that released them,
// and the `... value` line is printed only by the call that had a payload, so a
// build that returns through `?` without releasing the frame is missing exactly
// the two `drop` lines of that arm and prints the caller's line straight after the
// value — a leak of whatever the local owned, which no stdout would otherwise show.
//
// Every call is matched rather than printed with `{:?}`, so this case measures the
// `?` path alone.
// ---
struct Guard(&'static str);

impl Drop for Guard {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn lift(tag: Guard, n: i64) -> Option<i64> {
    let inner = Guard("option local");
    let got = if n > 0 { Some(n) } else { None };
    let value = got?;
    println!("option value {}", value);
    Some(value * 2)
}

fn checked(tag: Guard, n: i64) -> Result<i64, &'static str> {
    let inner = Guard("result local");
    let got = if n > 0 { Ok(n) } else { Err("bad") };
    let value = got?;
    println!("result value {}", value);
    Ok(value + 1)
}

fn main() {
    match lift(Guard("option param"), 2) {
        Some(v) => println!("some {}", v),
        None => println!("none"),
    }
    match lift(Guard("option param"), -2) {
        Some(v) => println!("some {}", v),
        None => println!("none"),
    }
    match checked(Guard("result param"), 5) {
        Ok(v) => println!("ok {}", v),
        Err(e) => println!("err {}", e),
    }
    match checked(Guard("result param"), -5) {
        Ok(v) => println!("ok {}", v),
        Err(e) => println!("err {}", e),
    }
}
