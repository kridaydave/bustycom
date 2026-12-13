// kind = "error"
// code = "E0407"
//
// An impl writes a method its trait does not declare: rustc's
// `method `b` is not a member of trait `T``. The trait's own method is `a`, and
// nothing in the block answers a name the trait never promised, so every call
// `x.b()` would resolve to nothing.
// ---
trait T {
    fn a(&self) -> i64;
}

struct S {
    n: i64,
}

impl T for S {
    fn a(&self) -> i64 {
        self.n
    }

    fn b(&self) -> i64 {
        self.n + 1
    }
}

fn main() {
    let s = S { n: 1 };
    println!("{}", s.a());
}
