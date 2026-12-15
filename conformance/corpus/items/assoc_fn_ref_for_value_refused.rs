// kind = "error"
// code = "E0308"
//
// `S::take(&mut s)` for `fn take(self)`: the path form wants a value and the argument
// is a reference, so rustc is `E0308`. A build that accepts it moves the value out
// from behind a borrow.
// ---
struct S {
    n: i64,
}

impl S {
    fn take(self) -> i64 {
        self.n
    }
}

fn main() {
    let mut s = S { n: 3 };
    println!("{}", S::take(&mut s));
}
