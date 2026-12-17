// kind = "pass"
// stdout = "1|  \n2|hi\ndone\n"
// exit = 0
//
// `Indented(&mut *boxed)` — anyhow's shape: a `W: ?Sized` sink struct holding
// `&'a mut W`, instantiated with `W = dyn fmt::Write`. The constructor's bound
// `W: Write` asked whether the object type implements its own trait, and this
// build had no row for it: rustc generates `impl Trait for dyn Trait` for every
// object-safe trait and writes it nowhere, so `dyn Write: Write` answered
// `E0277`.
//
// The instantiation is also the one place a `&'a mut W` field holds an object:
// `W` settles to the object type, and the field's type is the two-word reference
// a written `&mut dyn` is. `self.0.write_str(s)` is then the object's dispatch,
// with the wrapper's own `write_str` in front of it, so the sink sees the
// indented piece and the text as two calls — the count in the output is what says
// the wrapper's body ran and the object's table was reached through the field.
// ---
use core::fmt::{self, Write};

struct Indented<'a, W: ?Sized>(&'a mut W);

impl<'a, W: fmt::Write + ?Sized> fmt::Write for Indented<'a, W> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0.write_str("  ")?;
        self.0.write_str(s)
    }
}

struct Lines {
    count: i64,
}

impl Write for Lines {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.count = self.count + 1;
        println!("{}|{}", self.count, s);
        fmt::Result::Ok(())
    }
}

fn main() {
    let mut boxed: Box<dyn Write> = Box::new(Lines { count: 0 });
    {
        let mut sink = Indented(&mut *boxed);
        let _ = sink.write_str("hi");
    }
    println!("done");
}
