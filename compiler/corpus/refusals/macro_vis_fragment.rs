// The `vis` fragment specifier is not implemented in this build, and a matcher it
// cannot read is refused by name rather than matched as something else. rustc
// compiles this and prints `4`, so the refusal is the divergence.
macro_rules! mk { ($v:vis struct S { x: i64 }) => { $v struct S { x: i64 } } }
mk!(pub struct S { x: i64 });
fn main() { let s = S { x: 4 }; println!("{}", s.x); }
