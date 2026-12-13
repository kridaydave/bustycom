// kind = "pass"
// stdout = "10\n9\n"
// exit = 0
// ---
//
// `$crate` resolves to the crate root in a nested expansion: `outer!(3)` expands
// to `inner!() + 3`, and `inner!()` expands to `$crate::a::helper()` = 7, so 10.
// `#[macro_export]` puts `exported!` in the crate root, so a bare `exported!()`
// reaches it from another module and yields 9.
#[macro_use]
mod a {
    pub fn helper() -> i64 { 7 }
    macro_rules! inner { () => { $crate::a::helper() } }
    macro_rules! outer { ($v:expr) => { inner!() + $v } }
}
mod b {
    #[macro_export]
    macro_rules! exported { () => { 9 } }
}
fn main() {
    println!("{}", outer!(3));
    println!("{}", exported!());
}
