// kind = "pass"
// stdout = "i64\n"
// exit = 0
//
// `stringify!` writes its tokens back as a string literal: `serde` stringifies a
// metavariable-bound identifier for its error messages.
// ---
fn main() { println!("{}", stringify!(i64)); }
