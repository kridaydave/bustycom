// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// The trait name instead of the method: `IntoIterator::into_iter(c)` on the same
// declared iterator. rustc resolves the associated function through the blanket
// `impl<I: Iterator> IntoIterator for I`, and the value it hands back is the iterator
// itself, so the loop prints what `c.into_iter()` prints.
//
// `Iterator::into_iter(c)` — the other trait named at the callee — is not this
// program: rustc refuses that spelling in every edition (`E0782` reading `Iterator` as
// a type in 2021 and later), which is why the negative here is the trait that owns the
// method.
// ---
struct Countdown {
    n: u32,
}

impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            None
        } else {
            self.n -= 1;
            Some(self.n + 1)
        }
    }
}

fn main() {
    let c = Countdown { n: 3 };
    let mut total = 0;
    for x in IntoIterator::into_iter(c) {
        total += x;
    }
    println!("{}", total);
}
