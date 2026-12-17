// A `block` fragment matches one `{ … }` group and nothing else: rustc answers
// "no rules expected `3`" for `m!(3)`, and never reads a bare token, an `unsafe`
// or a `const` in front of a block as the block itself.
macro_rules! m { ($b:block) => { $b } }
fn main() { let x = m!(3); println!("{}", x); }
