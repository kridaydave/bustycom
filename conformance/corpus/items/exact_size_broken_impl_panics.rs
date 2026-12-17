// kind = "pass"
// stdout = "Some(1)\n"
// exit = 101
//
// `ExactSizeIterator::len` is not only a read: rustc's provided body asserts that
// the walk's bounds agree —
// `let (lower, upper) = self.size_hint(); assert_eq!(upper, Some(lower)); lower`
// — so an impl that leaves `size_hint` at `Iterator`'s default `(0, None)` is the
// broken one rustc aborts on. The first cut of the provided body here was
// `self.size_hint().0`, which answered `0` where rustc panics: a program that
// aborts there printed a number here, and that is the permissive direction.
//
// The `Some(1)` before the abort is the line that proves the walk ran: the
// assertion fires at `len()`, after one item. Words go to stderr, which this rig
// does not compare; the exit code is the claim.
// ---
struct Counter {
    n: usize,
    at: usize,
}

impl Iterator for Counter {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        if self.at >= self.n {
            return None;
        }
        self.at += 1;
        Some(self.at)
    }
}

impl ExactSizeIterator for Counter {}

fn main() {
    let mut c = Counter { n: 3, at: 0 };
    println!("{:?}", c.next());
    println!("{}", c.len());
}
