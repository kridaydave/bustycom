// kind = "pass"
// stdout = "3\n2\n1\n2\n1\n"
// exit = 0
//
// `for v in c.rev()` over a type with its own `impl DoubleEndedIterator`: the walk
// is `c`'s `next_back`, printed per turn so the order is the claim — a `Rev` that
// walked forwards prints `1 2 3`. The last two lines call `next_back` by hand on a
// fresh iterator, which is the same method the loop used.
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

impl core::iter::FusedIterator for Countdown {}

fn main() {
    let c = Countdown { n: 3 };
    for v in c.rev() {
        println!("{}", v);
    }
    let mut d = Countdown { n: 2 };
    println!("{}", d.next_back().unwrap());
    println!("{}", d.next_back().unwrap());
}
