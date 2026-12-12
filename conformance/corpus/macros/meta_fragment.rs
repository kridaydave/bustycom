// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// the `meta` fragment specifier takes one attribute's contents, so a macro can
// forward `$(#[$m:meta])*` — `serde`'s `forwarded_impl!` shape.
// ---
macro_rules! keep { ($(#[$m:meta])* fn f() {}) => { $(#[$m])* fn g() -> i64 { 1 } } }
keep!(#[inline] fn f() {});
fn main() { println!("{}", g()); }
