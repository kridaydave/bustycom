// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// ---
// A method reached through two shared references and then a user `Deref`: `rr`
// is `&&S`, `S: Deref<Target = str>`, and `rr.clone()` answers `&S` (the blanket
// `impl<T> Clone for &T` at `T = S`) while `c.len()` is `str::len` through the
// last step. The `deref` call used to be handed the reference *as written*, so
// MIR had no expression for it and the body died with `BUSTY001` — an internal
// error on a program rustc compiles.
use std::ops::Deref;

struct S(String);

impl Deref for S {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

fn main() {
    let a = S(String::from("x"));
    let r = &a;
    let rr = &r;
    let c = rr.clone();
    println!("{}", c.len());
}
