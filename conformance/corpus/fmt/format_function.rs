// kind = "pass"
// stdout = "n is    3\n(1, 2)\nplain\n"
// exit = 0
// ---
//
// `alloc::fmt::format`: an `Arguments` rendered into a `String` of its own. It is
// the function `format!` expands to and the one `anyhow`'s `format_err` renders an
// interpolated message with, so it is declared at the path rustc declares it —
// `alloc::fmt::format` — and not in `core::fmt`, where rustc has no `format` at all.
//
// Three rows, because three things have to survive the render: a placeholder's
// spec (`{:>4}`, whose padding must land inside the string), a value that reaches
// the formatter through its own `Display` impl, and a format string with nothing
// in it. The third call's `Arguments` is the value a caller holds; it cannot be
// held across a statement in either compiler, so the text has to be copied out of
// it — which is the whole of what this function does here.
extern crate alloc;

use core::fmt::{self, Display, Formatter, Result};

struct Pair {
    a: i64,
    b: i64,
}

impl Display for Pair {
    fn fmt(&self, f: &mut Formatter) -> Result {
        write!(f, "({}, {})", self.a, self.b)
    }
}

fn render(args: fmt::Arguments) -> String {
    alloc::fmt::format(args)
}

fn main() {
    let n = 3;
    println!("{}", alloc::fmt::format(format_args!("n is {:>4}", n)));
    println!("{}", render(format_args!("{}", Pair { a: 1, b: 2 })));
    println!("{}", alloc::fmt::format(format_args!("plain")));
}
