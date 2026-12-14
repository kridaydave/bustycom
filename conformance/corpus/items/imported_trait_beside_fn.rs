// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// An imported trait and a function of one name: `use core::fmt::Display;` puts
// the trait in the type namespace and the call `Display()` is the function's,
// because a call resolves in the value namespace. The import gives the trait a
// name; it does not give it a callee.
// ---
use core::fmt::Display;

fn Display() -> u8 {
    9
}

fn main() {
    println!("{}", Display());
}
