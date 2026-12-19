// kind = "pass"
// stdout = "2\nb\nfalse\ntrue\n1\na\n"
// exit = 0
//
// An `Option` holding a reference to a slice of anything but bytes. `&[u8]` had a
// payload row of its own while `&[Str]` and `&[Id]` were refused by name, so the
// payload list knew one slice and not the two words a slice is: a data pointer
// beside a length, whose element a payload reading back out has to name.
//
// The payload is now the slice's own row, so the three shapes a crate writes —
// the field, the function that answers `Some(&self.field)` through `Vec`'s
// coercion to a slice, and the function that answers `None` when the field is
// empty — all type, and `len` and an index read the length and the element the
// borrow names.
// ---
struct Str(&'static str);

struct Names {
    fixed: Option<&'static [Str]>,
    dynamic: Vec<Str>,
}

impl Names {
    fn dynamic_names(&self) -> Option<&[Str]> {
        if self.dynamic.is_empty() {
            None
        } else {
            Some(&self.dynamic)
        }
    }
}

fn main() {
    let mut names = Names { fixed: Some(&[Str("a"), Str("b")]), dynamic: Vec::new() };
    match names.fixed {
        Some(items) => {
            println!("{}", items.len());
            println!("{}", items[1].0);
        }
        None => println!("none"),
    }
    println!("{}", names.dynamic_names().is_some());
    names.dynamic.push(Str("a"));
    match names.dynamic_names() {
        Some(items) => {
            println!("{}", items.is_empty() == false);
            println!("{}", items.len());
            println!("{}", items[0].0);
        }
        None => println!("no names"),
    }
}
