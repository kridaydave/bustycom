// kind = "pass"
// stdout = "3\n3\n6\n4\n"
// exit = 0
//
// `impl ExactSizeIterator`: `len` is provided by the trait from `size_hint`, as
// rustc provides it, and this impl overrides both — the overriding half is what
// `anyhow`'s `Chain` writes, and the inheriting half is what `clap_builder` writes
// (`impl ExactSizeIterator for Values<T> {}`, with no `len` at all). The marker
// bound carries `Self::Item` into the overridden `size_hint`, and a bound
// `I: ExactSizeIterator` reaches `len` with no import — the trait is in rustc's
// prelude.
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

/// An iterator that names the trait and writes no `len` at all, which is rustc's
/// other spelling of the impl and `clap_builder`'s own.
struct Inherits {
    n: u32,
}

impl Iterator for Inherits {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.n as usize, Some(self.n as usize))
    }
}

impl ExactSizeIterator for Inherits {}

fn main() {
    let c = Countdown { n: 3 };
    println!("{}", c.len());
    println!("{}", count(&c));
    let mut total = 0;
    for x in c {
        total = total + x;
    }
    println!("{}", total);
    let h = Inherits { n: 4 };
    println!("{}", h.len());
}
