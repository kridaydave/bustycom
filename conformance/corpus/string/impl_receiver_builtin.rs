// kind = "pass"
// stdout = "7\n5\n"
// exit = 0
//
// A trait method with a `&self` receiver whose self type is a builtin: `impl Mk for
// String`. The receiver position is the one place a reference to a builtin was
// missing — `fn take(s: &String)` already compiled — and the shape every trait impl
// on a builtin needs, including `ToOwned::to_owned(&self)`. The struct impl beside
// it is the contrast: an `&self` on a declared type is the same call.
// ---
trait Mk {
    fn mk(&self) -> usize;
}

impl Mk for String {
    fn mk(&self) -> usize {
        7
    }
}

struct W {
    s: String,
}

impl Mk for W {
    fn mk(&self) -> usize {
        self.s.len()
    }
}

fn main() {
    let s = String::from("hello");
    println!("{}", s.mk());
    let w = W { s };
    println!("{}", w.mk());
}
