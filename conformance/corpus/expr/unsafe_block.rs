// kind = "pass"
// stdout = "x\n"
// exit = 0
// ---
// An `unsafe` block is a scope, not a statement of its own: the empty one here
// compiles, and the `println!` after it runs. This case was a refusal until the
// block was implemented, and it is promoted to what the compiler now does.
fn main() { unsafe { } println!("x"); }
