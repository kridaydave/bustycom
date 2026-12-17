// kind = "error"
// code = "E0107"
//
// An `impl Trait` argument is an anonymous type parameter, and rustc counts none
// of the nameable ones: `render::<i32>(7)` on `fn render(value: impl Display)`
// is "function takes 0 generic arguments but 1 generic argument was supplied",
// with the note that `impl Trait` cannot be specified as a generic argument.
// A build that appended the anonymous parameter to the written list and stopped
// there accepts this and silently instantiates it.
// ---
use std::fmt::Display;

fn render(value: impl Display) -> String {
    format!("[{}]", value)
}

fn main() {
    println!("{}", render::<i32>(7));
}
