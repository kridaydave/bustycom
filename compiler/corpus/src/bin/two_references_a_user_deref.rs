// A method reached through two shared references and then a user `Deref`:
// `rr.clone()` on an `rr: &&S` answers `&S` (the blanket `Clone for &T` at
// `T = S`), and `c.len()` is `str::len` through `S: Deref<Target = str>`. The
// `deref` call used to be handed the reference as written, so MIR had no
// expression for it and the body died with an internal `BUSTY001`.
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
