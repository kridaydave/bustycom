// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// An included file that includes another one: the second file is reached only
// through the first, so the walk has to follow `include!` from a file it reached
// by `include!` and not only from the crate root.
// ---
include!("first.rs");

fn main() {
    println!("{}", first_value());
}
