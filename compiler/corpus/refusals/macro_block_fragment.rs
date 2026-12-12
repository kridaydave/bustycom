// The `block` fragment specifier is not implemented in this build, and a matcher
// it cannot read is refused by name rather than matched as something else. rustc
// compiles this program and prints `3`, so the refusal is the divergence.
macro_rules! block { ($b:block) => { $b } }
fn main() { let x = block!({ 3 }); println!("{}", x); }
