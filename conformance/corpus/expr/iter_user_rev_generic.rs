// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// A `.rev()` inside a function bounded on `I: DoubleEndedIterator` with its item
// pinned: the `Item` binding is the supertrait `Iterator`'s, which is where rustc
// declares it and where an `impl DoubleEndedIterator for C` binds nothing. 3 + 2 + 1
// is the sum, so a `Rev` that walked forwards (or not at all) prints something else.
// ---
struct Countdown {
    n: u32,
}

impl Iterator for Countdown {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        self.n = self.n - 1;
        Some(self.n + 1)
    }
}

impl DoubleEndedIterator for Countdown {
    fn next_back(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        let last = self.n;
        self.n = self.n - 1;
        Some(last)
    }
}

fn backwards<I: DoubleEndedIterator<Item = u32>>(it: I) -> u32 {
    let mut total = 0;
    for v in it.rev() {
        total = total + v;
    }
    total
}

fn main() {
    println!("{}", backwards(Countdown { n: 3 }));
}
