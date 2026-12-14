// kind = "pass"
// stdout = "Named { id: 7, live: true, label: \"x y\" }\nChained { a: -1, b: 250 }\nUnit\nNamed { id: 0, live: false, label: \"\" }\n"
// exit = 0
//
// `Formatter::debug_struct`, `DebugStruct::field` and `DebugStruct::finish`:
// the builder a `Debug` body fills, in rustc's bytes — the name once on the first
// field, `, ` between fields, ` }` at the finish, and the bare name for a struct
// with no fields. A `String` is one of the field values, because a builder reaches
// its value through a `T: Debug` parameter and `Debug for String` is the impl the
// floor carries for it.
// ---
use core::fmt::{self, Debug};

struct Named {
    id: i64,
    live: bool,
    label: String,
}

impl Debug for Named {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut d = f.debug_struct("Named");
        d.field("id", &self.id);
        d.field("live", &self.live);
        d.field("label", &self.label);
        d.finish()
    }
}

struct Chained {
    a: i64,
    b: i64,
}

impl Debug for Chained {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Chained").field("a", &self.a).field("b", &self.b).finish()
    }
}

struct Unit;

impl Debug for Unit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Unit").finish()
    }
}

fn main() {
    println!("{:?}", Named { id: 7, live: true, label: String::from("x y") });
    println!("{:?}", Chained { a: -1, b: 250 });
    println!("{:?}", Unit);
    let named = Named { id: 0, live: false, label: String::new() };
    println!("{}", format!("{:?}", named));
}
