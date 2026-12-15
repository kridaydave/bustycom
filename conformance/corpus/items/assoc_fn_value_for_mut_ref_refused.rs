// kind = "error"
// code = "E0308"
//
// `S::bump(s, 4)` for `fn bump(&mut self, ..)`: worse than a type error, a build that
// accepts it writes through a copy of the caller's local and prints `3` where rustc
// refuses, so the mutation silently disappears.
// ---
struct S {
    n: i64,
}

impl S {
    fn bump(&mut self, by: i64) {
        self.n = self.n + by;
    }
}

fn main() {
    let mut s = S { n: 3 };
    S::bump(s, 4);
    println!("{}", s.n);
}
