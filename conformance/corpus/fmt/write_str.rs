// kind = "pass"
// stdout = "[abc]\n"
// exit = 0
//
// `Formatter::write_str` is the leaf a `Display` impl writes literal text with,
// beside `write!` for the formatted pieces.
// ---
use core::fmt::{self, Display};

struct Triple {
    n: i64,
}

impl Display for Triple {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a");
        f.write_str("b");
        f.write_str("c");
        core::fmt::Result::Ok(())
    }
}

fn main() {
    println!("[{}]", Triple { n: 9 });
}
