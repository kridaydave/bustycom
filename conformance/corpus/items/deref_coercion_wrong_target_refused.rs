// kind = "error"
// code = "E0308"
//
// The other side of `deref_coercion_at_an_argument.rs`: a user `Deref` whose
// `Target` is *not* the text the parameter declares is rustc's `E0308`, and a type
// with no `Deref` at all is the same refusal. Opening the argument's coercion gate
// to every reference of a declared struct is what would compile this and print 1 —
// a program rustc rejects.
// ---
use std::ops::Deref;

struct Count(u32);

impl Deref for Count {
    type Target = u32;

    fn deref(&self) -> &u32 {
        &self.0
    }
}

fn main() {
    let n = Count(1);
    let absent: Option<&str> = None;
    println!("{}", absent.unwrap_or(&n));
}
