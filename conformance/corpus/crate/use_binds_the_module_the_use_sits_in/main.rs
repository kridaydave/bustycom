// kind = "pass"
// stdout = "99\n99\n"
// exit = 0
// notes = "`use helper;` inside `m::f` names the module `m` declares, not the path dependency of the same name: rustc prints 99 twice and a resolver that consulted the extern prelude first printed 7 99. No refusal moved, only the value, which is why this needs a case and not a gate row"
//
// The dependency is real (`helper = { path = "helper" }`), so the name is in the extern
// prelude; the module the `use` sits in holds a child of that name, and rustc answers the
// child first. Fixture `p12_submodule_local` from the #1359 review.
// ---
mod m {
    pub mod helper { pub fn seven() -> u8 { 99 } }
    pub fn f() -> u8 {
        use helper;
        helper::seven()
    }
}
fn main() {
    println!("{}", m::f());
    println!("{}", m::helper::seven());
}
