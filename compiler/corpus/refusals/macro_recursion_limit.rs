// A macro that expands to itself. rustc stops at its \`recursion_limit\` of 128
// with "recursion limit reached while expanding \`echo!\`"; this build stops at
// the same 128 and names the same macro, under BUSTY004.
macro_rules! echo { ($($t:tt)*) => { echo!($($t)*) } }
fn main() { echo!(); }
