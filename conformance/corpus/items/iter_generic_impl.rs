// kind = "pass"
// stdout = "10\n20\n30\n"
// exit = 0
//
// `impl<I: Iterator> Iterator for Backwards<I>` — a trait impl generic over a
// parameter bounded by a *prelude* trait, with the item bound to `I::Item`. The bound
// is what a real crate's every adapter is written with, and the item type names
// a projection through the parameter, so dispatching `next` needs three things
// this build had apart: the trait in scope without a `use`, `Counter: Iterator`
// answered by the crate's own impl rather than only by the `Vec`/array shapes,
// and `Option<I::Item>` normalised at the instantiation.
// ---
struct Backwards<I> {
    inner: I,
}

impl<I: Iterator> Iterator for Backwards<I> {
    type Item = I::Item;
    fn next(&mut self) -> Option<I::Item> {
        self.inner.next()
    }
}

struct Counter {
    n: u32,
}

impl Iterator for Counter {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        self.n = self.n + 1;
        if self.n <= 3 {
            Some(self.n * 10)
        } else {
            None
        }
    }
}

fn main() {
    let mut b = Backwards { inner: Counter { n: 0 } };
    while let Some(v) = b.next() {
        println!("{}", v);
    }
}
