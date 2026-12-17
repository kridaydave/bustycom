// kind = "pass"
// stdout = "[\ninner\n]\n"
// exit = 0
//
// `writeln!(f)` with no format at all. rustc's writer macros take their sink as
// the first argument and their format second, and the format may be absent — the
// call writes just the newline, which is `f.write_fmt(format_args!("\n"))`.
// anyhow's `Error::debug` writes one between causes (`src/fmt.rs:33`).
//
// The sink is the only argument, so a build that reads a format literal by
// position finds none and refused the call as a writer macro with no writer. The
// two bare `writeln!`s bracket a `write!` so the newline's *position* is what the
// bytes show, not merely that something was written.
// ---
use std::fmt::{self, Display};

struct Block;
impl Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f)?;
        write!(f, "inner")?;
        writeln!(f)?;
        Ok(())
    }
}

fn main() {
    println!("[{}]", Block);
}
