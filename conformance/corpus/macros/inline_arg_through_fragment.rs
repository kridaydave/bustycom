// kind = "pass"
// stdout = "x is 7\n"
// exit = 0
//
// A format string a *call site* passes into a macro through a literal fragment
// keeps the call site's syntax context, so its inline argument names the caller's
// local — rustc's rule, and the reason the refusal for a transcriber-written
// format string is keyed on which side wrote the literal.
// ---
macro_rules! log {
    ($s:literal) => {
        println!($s)
    };
}

fn main() {
    let x = 7i64;
    log!("x is {x}");
}
