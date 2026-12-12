// `$crate` in a transcriber is the defining crate's own root: `$crate::helper`
// is `crate::helper`, so a macro written beside `helper` reaches it. The helper
// is defined in this crate, which is exactly the case a bare `crate` keyword and
// a crate-relative path agree on.
macro_rules! call { () => { $crate::helper() } }
fn helper() -> i64 { 1 }
pub fn main() { println!("{}", call!()); }
