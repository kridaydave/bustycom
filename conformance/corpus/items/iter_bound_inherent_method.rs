// kind = "pass"
// stdout = "10\n"
// exit = 0
//
// An *inherent* method on a generic block whose parameter is bounded by
// `Iterator` at the item `u32`, and the body calls `next` on that parameter. The
// receiver's impl parameter is open, so the call inside the body is answered by
// the bound and the item type is the binding the bound wrote, not a projection
// the checker has to guess.
// ---
struct Drain<I> {
    inner: I,
}

impl<I: Iterator<Item = u32>> Drain<I> {
    fn drain_all(&mut self) -> u32 {
        let mut total = 0;
        while let Some(v) = self.inner.next() {
            total = total + v;
        }
        total
    }
}

struct Counter {
    n: u32,
}

impl Iterator for Counter {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        self.n = self.n + 1;
        if self.n <= 4 {
            Some(self.n)
        } else {
            None
        }
    }
}

fn main() {
    let mut d = Drain { inner: Counter { n: 0 } };
    println!("{}", d.drain_all());
}
