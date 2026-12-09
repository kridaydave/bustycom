// `format_args!` produces the text a `write!` and a `Display` impl carry: the
// pieces are formatted here rather than borrowed, so the value owns its text and a
// struct can store one, clone it and print it through `Display`.
//
// rustc's `Arguments` borrows the pieces of the call that built it; this build's
// owns them, which is the divergence the README names — the text printed is the
// same either way.
use core::fmt;

#[derive(Clone)]
struct Pair<'a> {
    label: &'a str,
    args: fmt::Arguments<'a>,
}

impl<'a> fmt::Display for Pair<'a> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let _ = write!(f, "{}={}", self.label, self.args);
        fmt::Result::Ok(())
    }
}

fn main() {
    let pair = Pair { label: "n", args: format_args!("{}{}", 1, "x") };
    println!("{}", pair.clone());
    println!("{}", format_args!("plain {}", 42));
    let moved = pair;
    println!("{}", moved);
}
