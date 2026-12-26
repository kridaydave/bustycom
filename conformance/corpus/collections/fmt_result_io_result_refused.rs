// kind = "error"
// code = "E0308"
//
// `fmt::Result` is `Result<(), fmt::Error>` and `io::Result<()>` is
// `Result<(), io::Error>`: the error type parameter is what keeps them apart.
// Losing it — a `fmt::Result` that answered any `Result` — would accept this
// call, and rustc's E0308 on the argument is the sentence this pins.
// ---
use std::fmt;
use std::io;

fn takes_fmt(r: fmt::Result) -> bool {
    r.is_ok()
}

fn main() {
    let io_r: io::Result<()> = Ok(());
    println!("{}", takes_fmt(io_r));
}
