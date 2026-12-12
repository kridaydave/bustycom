// kind = "pass"
// stdout = "21\n11\n1\nseen 3\n"
// exit = 0
//
// memchr's `Rev<I>` shaped as a declaration the crate writes rather than as a
// builtin special case: a struct holding the inner iterator and
// `impl<I: Iterator> Iterator for Rev<I>` with `type Item = I::Item`. This build
// declares no `DoubleEndedIterator`, so this `Rev` forwards `next` instead of
// reversing; what the case pins is that the declaration shape dispatches — the
// adapter is a user type with a user impl, and its `next` runs on a user
// iterator.
// ---
struct Rev<I> {
    inner: I,
}

impl<I: Iterator> Iterator for Rev<I> {
    type Item = I::Item;
    fn next(&mut self) -> Option<I::Item> {
        self.inner.next()
    }
}

struct Countdown {
    left: u32,
}

impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.left == 0 {
            return None;
        }
        self.left = self.left - 1;
        Some(self.left * 10 + 1)
    }
}

fn main() {
    let mut r = Rev { inner: Countdown { left: 3 } };
    let mut seen = 0;
    while let Some(v) = r.next() {
        println!("{}", v);
        seen = seen + 1;
    }
    println!("seen {}", seen);
}
