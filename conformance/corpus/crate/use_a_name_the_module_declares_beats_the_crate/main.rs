// kind = "pass"
// stdout = "99\n7\n"
// exit = 0
// notes = "`use helper;` inside `m::f` names the module `m` declares, not the crate of the same name: the two `seven`s answer 99 and 7, and a resolver that preferred the extern prelude for a one-segment `use` printed 7 7 — no refusal moved, only the value. The crate `helper` is a path dependency so the name really is in the extern prelude"
//
// This is the case the corpus could not have caught before: a dependency whose name
// collides with a module the *using* module declares. rustc binds the module, because a
// name the current module holds is resolved before the extern prelude; the extern prelude
// answers only when this module holds nothing of that name.
// ---
mod m {
    pub mod helper {
        pub fn seven() -> u8 {
            99
        }
    }

    pub fn f() -> u8 {
        use helper;
        helper::seven()
    }
}

fn main() {
    println!("{}", m::f());
    println!("{}", helper::seven());
}
