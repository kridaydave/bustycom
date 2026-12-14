// kind = "pass"
// stdout = "3\n3\n6\n"
// exit = 0
//
// `impl ExactSizeIterator`: `len` is the trait's required method (rustc provides its
// body from `size_hint`; this build refuses a trait method with one, so the impl
// writes it), the marker bound carries `Self::Item` into an overridden `size_hint`,
// and a bound `I: ExactSizeIterator` reaches `len` with no import — the trait is in
// rustc's prelude.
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

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl ExactSizeIterator for Countdown {
    fn len(&self) -> usize {
        self.n as usize
    }
}

fn count<I: ExactSizeIterator>(it: &I) -> usize {
    it.len()
}

fn main() {
    let c = Countdown { n: 3 };
    println!("{}", c.len());
    println!("{}", count(&c));
    let mut total = 0;
    for x in c {
        total = total + x;
    }
    println!("{}", total);
}
