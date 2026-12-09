// kind = "pass"
// stdout = "true 0\nfalse 3\nfalse 2\n"
// exit = 0
//
// `len` and `is_empty` on a sequence are built into the compiler rather than
// declared, and a receiver that reaches a `&str` through a user
// `Deref` whose target is `str` must find them exactly where a `&str` written directly
// does — including through a field of a struct.
// ---
use core::ops::Deref;

struct Name {
    text: &'static str,
}

impl Deref for Name {
    type Target = str;
    fn deref(&self) -> &str {
        self.text
    }
}

struct Wrapper {
    name: Name,
}

fn main() {
    let w = Wrapper { name: Name { text: "" } };
    println!("{} {}", w.name.is_empty(), w.name.len());
    let v = Wrapper { name: Name { text: "abc" } };
    println!("{} {}", v.name.is_empty(), v.name.len());
    let direct = Name { text: "xy" };
    println!("{} {}", direct.is_empty(), direct.len());
}
