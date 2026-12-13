// kind = "error"
// code = "E0428"
// ---
//
// Two `#[macro_export] macro_rules!` of one name, in different modules, both claim
// the crate-root macro namespace: rustc refuses the second with E0428 rather than
// letting the later definition win silently.
mod a {
    #[macro_export]
    macro_rules! dup { () => { 1 } }
}
mod b {
    #[macro_export]
    macro_rules! dup { () => { 2 } }
}
fn main() {
    let _ = dup!();
}
