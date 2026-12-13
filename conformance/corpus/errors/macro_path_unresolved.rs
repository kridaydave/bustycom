// kind = "error"
// code = "E0433"
// ---
//
// `crate::helper::name!` does not name a path-addressable macro: a plain
// `macro_rules!` in a module is not reachable by path (only a `#[macro_export]`
// one is, at `crate::name`), so rustc reports E0433 rather than finding it.
mod helper {
    macro_rules! name { () => { 12 } }
}
fn main() {
    let _ = crate::helper::name!();
}
