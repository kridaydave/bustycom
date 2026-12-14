// kind = "pass"
// stdout = "boom 4\ndescription() is deprecated; use Display\n"
// exit = 0
//
// `impl Error for Boom {}` names no method at all: the `Display` its coercion
// needs is the impl written below it, and the `description` its table carries is
// the trait's provided body, so a build that required either of them refused to
// coerce `Box<Boom>` to `Box<dyn Error>` — which it did, before the trunk repair.
// The existing field case writes `description` itself and so cannot see this.
// ---
use std::error::Error;
use std::fmt;

#[derive(Debug)]
struct Boom {
    code: i64,
}

impl fmt::Display for Boom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "boom {}", self.code)
    }
}

impl Error for Boom {}

fn main() {
    let e: Box<dyn Error> = Box::new(Boom { code: 4 });
    println!("{}", e);
    println!("{}", e.description());
}
