// kind = "pass"
// stdout = "11\n11\n"
// exit = 0
// ---
//
// A `#[macro_export]` macro in a submodule, reached by an absolute path: `crate::name!`
// and `$crate::name!` (the latter from inside another macro) both resolve to the
// crate-root export and yield 11.
mod helper {
    #[macro_export]
    macro_rules! name { () => { 11 } }
}
macro_rules! call_it { () => { $crate::name!() }; }
fn main() {
    println!("{}", crate::name!());
    println!("{}", call_it!());
}
