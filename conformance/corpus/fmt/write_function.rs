// kind = "pass"
// stdout = "true \"  1.50|0x00ff| ab  |7\"\nfalse \"\"\nfalse \"ahalf\"\n"
// exit = 0
//
// `fmt::write(&mut sink, format_args!(…))` is how a `Display` impl renders a value
// into a buffer it does not know the type of: rustc hands the sink the whole
// `Arguments` and answers the sink's own `Result`. This build's `Arguments` already
// holds its text, so the call is one `write_str` — the bytes are the ones rustc
// writes, width, precision, radix and fill included — and the answer is `Result::Err`
// where rustc answers it, never a panic.
//
// Three failures, told apart by where the bytes stopped. A sink with no room
// refuses the piece and the buffer keeps nothing. A formatter that refuses writes
// its text up to that piece and then reports the `Err`, so the pieces after it are
// never written (`"ahalf"`, not `"ahalfbc"`); rustc's own adapter does the same, one
// piece at a time.
// ---
use std::fmt;

struct Screen {
    text: String,
    room: usize,
}

impl fmt::Write for Screen {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.len() > self.room {
            return Err(fmt::Error);
        }
        self.room = self.room - s.len();
        self.text.push_str(s);
        Ok(())
    }
}

struct Refuse;

impl fmt::Display for Refuse {
    fn fmt(&self, _f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Err(fmt::Error)
    }
}

struct Half;

impl fmt::Display for Half {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("half")?;
        Err(fmt::Error)
    }
}

fn report(r: fmt::Result) -> bool {
    match r {
        fmt::Result::Ok(()) => true,
        fmt::Result::Err(_) => false,
    }
}

fn main() {
    let mut screen = Screen { text: String::new(), room: 64 };
    let widened = fmt::write(&mut screen, format_args!("{:>6.2}|{:#06x}|{:^5}|{}", 1.5, 255, "ab", 7));
    println!("{} {:?}", report(widened), screen.text.as_str());

    let mut short = Screen { text: String::new(), room: 3 };
    let refused = fmt::write(&mut short, format_args!("{}", "0123456789"));
    println!("{} {:?}", report(refused), short.text.as_str());

    let mut stop = Screen { text: String::new(), room: 64 };
    let stopped = fmt::write(&mut stop, format_args!("a{}b{}c", Half, Refuse));
    println!("{} {:?}", report(stopped), stop.text.as_str());
}
