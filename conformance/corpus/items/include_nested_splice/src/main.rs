// kind = "pass"
// stdout = "root nested\n"
// exit = 0
//
// A splice inside a splice: `sub/one.rs` includes `two.rs` from its own directory
// while the crate root still resolves beside itself.
// ---
include!("sub/one.rs");

static TEXT: &str = include_str!("expr.rs");

fn main() {
    println!("{}", TEXT.trim());
}
