// kind = "pass"
// stdout = "1 2\n1\n"
// exit = 0
// ---
// a `macro_rules!` definition is in scope for its own module and the modules
// inside it, never for a sibling: the module's `m` must not shadow the file's,
// and a call written in the module must see the module's
macro_rules! m { () => { 1 } }
mod a {
    macro_rules! m { () => { 2 } }
    pub fn f() -> i64 { m!() }
}
fn main() {
    println!("{} {}", m!(), a::f());
    println!("{}", m!());
}
