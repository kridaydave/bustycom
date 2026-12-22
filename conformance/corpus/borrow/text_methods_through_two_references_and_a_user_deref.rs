// kind = "pass"
// stdout = "1 [120]\nx\n"
// exit = 0
//
// ---
// The text methods a `Deref<Target = str>` hands the walk, asked through two
// shared references: `rr.len()`, `rr.as_bytes()` and `rr.to_string()` on an
// `rr: &&S`. The dereference produces the `&str` pair, and the methods a written
// `&str` receiver answers directly are answered on it — the same run of the rule
// that answers `len`/`is_empty` on a value a `Deref` produced. Before, a second
// reference was read as a second wrapper and refused by name.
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
    println!("{} {:?}", rr.len(), rr.as_bytes());
    let s = rr.to_string();
    println!("{}", s);
}
