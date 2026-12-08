// \`$crate\` is a crate-relative path, which this build has no form of: refused
// rather than transcribed as a bare \`crate\` the resolver would not read. The
// helper is defined, so rustc compiles this program and the refusal here is the
// divergence rather than a second opinion on a broken program.
macro_rules! call { () => { $crate::helper() } }
fn helper() -> i64 { 1 }
fn main() { println!("{}", call!()); }
