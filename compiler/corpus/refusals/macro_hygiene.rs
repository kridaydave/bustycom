// Macro hygiene: rustc keeps the macro's `x` and the call site's `x` apart and
// prints 1. This build resolves by name, so this expansion would print 7 — a
// wrong program — and it refuses instead, naming the identifier.
macro_rules! with_x { ($e:expr) => {{ let x = 7; $e }} }
fn main() {
    let x = 1;
    println!("{}", with_x!(x));
}
