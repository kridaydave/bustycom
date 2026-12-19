// kind = "pass"
// stdout = "99\n"
// exit = 0
// notes = "the alias spelling of the same shape: `use helper as h;` names the module `m` declares and prints 99, where a resolver that consulted the extern prelude first printed 7 — the alias reaches the same leaf, so one guard has to cover both spellings"
//
// Fixture `p16_use_alias_in_mod` from the #1359 review. `h::seven()` is the module's own
// function, and the crate's `seven` returns 7, so the two answers cannot be confused.
// ---
mod m {
    pub mod helper { pub fn seven() -> u8 { 99 } }
    pub fn f() -> u8 {
        use helper as h;
        h::seven()
    }
}
fn main() {
    println!("{}", m::f());
}
