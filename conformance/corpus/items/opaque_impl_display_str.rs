// kind = "pass"
// stdout = "[R]\n[]\n5\n"
// exit = 0
//
// An opaque return type over two `&str` branches has to satisfy the bounds it
// names: `impl Display + Copy` is `&str: Display` and `&str: Copy`, and both are
// builtin impls rustc ships with no impl row to write them in. `anstyle`'s
// `Style::render_reset` is exactly this shape, and it refused at the return type
// until the resolver answered the primitives and the two text shapes.
// ---
const RESET: &str = "R";

fn render_reset(flag: bool) -> impl core::fmt::Display + Copy {
    if flag { RESET } else { "" }
}

fn bare() -> impl core::fmt::Debug {
    5u8
}

fn main() {
    println!("[{}]", render_reset(true));
    println!("[{}]", render_reset(false));
    println!("{:?}", bare());
}
