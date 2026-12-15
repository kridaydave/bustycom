// kind = "pass"
// stdout = "Some(\"q\")\n[\"v\"]\nP { s: \"p\" }\nD(d)\n1\n(\"f\", 8) 8\n"
// exit = 0
//
// The other shapes a `{}`/`{:?}` argument can take when it is a value the statement
// built and that value owns a buffer: an `Option<String>`, a `Vec<String>`, a
// struct with a derived `Debug`, a struct with a `Display` impl, a tuple passed by
// value to a function, and a `format!` whose result outlives the call. Each leaves
// its temporary registered for one release, so every line prints and the program
// exits 0 — the neighbours of the tuple this build now binds once, pinned so that
// an argument which owns something is released exactly once by all of them.
// ---
use std::fmt::{self, Display};

#[derive(Debug)]
struct P {
    s: String,
}

struct D {
    s: String,
}

impl Display for D {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "D({})", self.s);
        core::fmt::Result::Ok(())
    }
}

fn take(t: (String, i64)) -> usize {
    t.0.len()
}

fn main() {
    println!("{:?}", Some(String::from("q")));
    println!("{:?}", vec![String::from("v")]);
    println!("{:?}", P { s: String::from("p") });
    println!("{}", D { s: String::from("d") });
    println!("{}", take((String::from("t"), 7i64)));
    let f = format!("{:?}", (String::from("f"), 8i64));
    println!("{} {}", f, f.len());
}
