// \`$crate\` is a crate-relative path, which this build has no form of: refused
// rather than transcribed as a bare \`crate\` the resolver would not read.
macro_rules! call { () => { $crate::helper() } }
fn main() { println!("{}", call!()); }
