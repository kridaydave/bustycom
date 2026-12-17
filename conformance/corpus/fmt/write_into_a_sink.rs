// kind = "pass"
// stdout = "true false 12\nfalse true 12\ntrue\nok: 7\n"
// exit = 0
//
// `core::fmt::write` drives a formatted value into a sink of the program's own
// choosing, and `fmt::Result` is read as the `Result<(), fmt::Error>` rustc's
// alias names, with `is_ok` and `is_err`. anyhow's `ensure` renders each side of
// a comparison into a 40-byte stack buffer this way (`src/ensure.rs:83`) and
// decides what to report on `is_ok`.
//
// The sink refuses any text carrying a `!`, so one buffer answers both an
// `Ok(())` and an `Err(fmt::Error)`, and a build that ignored the sink's answer
// would print the refused text as if it had been written. The refused write
// leaves the buffer as it was: `{}` of a `&str` hands the text over whole, so
// there is no partial piece to keep.
// ---
use std::fmt::{self, Write};

struct Buf {
    text: String,
}

impl Write for Buf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.bytes().any(|b| b == b'!') {
            return Err(fmt::Error);
        }
        self.text.push_str(s);
        Ok(())
    }
}

fn main() {
    let mut buf = Buf { text: String::new() };
    let kept = fmt::write(&mut buf, format_args!("{:?}", 12));
    println!("{} {} {}", kept.is_ok(), kept.is_err(), buf.text);
    let refused = fmt::write(&mut buf, format_args!("{}", "boom!"));
    println!("{} {} {}", refused.is_ok(), refused.is_err(), buf.text);
    let mut other = Buf { text: String::new() };
    let third = fmt::write(&mut other, format_args!("{} {}", "ok:", 7));
    println!("{}", third.is_ok());
    println!("{}", other.text);
}
