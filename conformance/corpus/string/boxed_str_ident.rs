// kind = "pass"
// stdout = "true false abc\ntrue false 3\n"
// exit = 0
//
// `Box<str>`: the two-word owning pointer rustc's `Ident` holds its text in
// (`proc-macro2`'s `src/fallback.rs:798`). It is built from a `&str` by the
// boxed slice's own allocation rvalue, compared as the text pair its words are,
// read through `*` and `&` as the `str` view, cloned by copying the block, and
// displayed through `f.write_str(&self.sym)` — the deref coercion from `&Box<str>`
// to `&str`. Every line is what rustc prints.
// ---
use core::fmt::{self, Display};

#[derive(Clone)]
struct Ident {
    sym: Box<str>,
    raw: bool,
}

impl Ident {
    fn new(string: &str) -> Ident {
        Ident { sym: Box::from(string), raw: false }
    }

    fn same_text(&self, other: &str) -> bool {
        if self.raw {
            other.starts_with("r#") && *self.sym == other[2..]
        } else {
            *self.sym == *other
        }
    }
}

impl Display for Ident {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.sym)
    }
}

impl PartialEq for Ident {
    fn eq(&self, other: &Ident) -> bool {
        self.sym == other.sym && self.raw == other.raw
    }
}

fn main() {
    let a = Ident::new("abc");
    let b = a.clone();
    let c = Ident::new("abd");
    println!("{} {} {}", a == b, a == c, a);
    println!("{} {} {}", a.same_text("abc"), a.same_text("abd"), a.sym.len());
}
