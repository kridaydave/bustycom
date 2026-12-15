// kind = "pass"
// stdout = "inner 1\nInner { n: 1 }\ninner 2\ninner 1\n"
// exit = 0
//
// Printing a **reference** to a boxed trait object: `&b` where `b: Box<dyn Error>`
// is the object the box owns, borrowed, so the print must not release it. Handing the
// formatter the owning pair ran the object's vtable drop inside the statement, and
// the binding's own drop freed the same block again — the program printed the right
// line and then aborted with `free(): double free detected in tcache 2`.
//
// The field line is the same defect one layer out (the second free came from the
// holder's glue), and the last line is the control: printed **by ownership**, the
// value moves and its block is freed exactly once.
// ---
use std::error::Error;
use std::fmt;

#[derive(Debug)]
struct Inner {
    n: i64,
}

impl fmt::Display for Inner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "inner {}", self.n)
    }
}

impl Error for Inner {}

struct Holder {
    err: Box<dyn Error>,
}

fn main() {
    let b: Box<dyn Error> = Box::new(Inner { n: 1 });
    println!("{}", &b);
    println!("{:?}", &b);
    let h = Holder { err: Box::new(Inner { n: 2 }) };
    println!("{}", &h.err);
    println!("{}", b);
}
