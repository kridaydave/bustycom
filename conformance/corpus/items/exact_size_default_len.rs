// kind = "pass"
// stdout = "3\nSome(1)\n2\n9\n"
// exit = 0
//
// `ExactSizeIterator::len` is rustc's one provided member of the trait, written
// as `self.size_hint().0`, so an impl may leave it out — `impl ExactSizeIterator
// for It {}` is a complete impl there. This build declared it required, so
// clap_builder's six `impl ExactSizeIterator for Values<T> {}` were `E0046 not
// all trait items implemented, missing: len`. The declaration now carries
// rustc's body, and the call reads the impl's own `size_hint` through it: 3 for
// a whole walk and 2 after one `next`.
//
// The last line is the other direction of the same rule: an impl that *writes*
// `len` overrides the default, so `Shouty` answers 9 where its `size_hint` would
// say 4. A build that ignored an override, or one that answered every impl with
// the default, gets a different third or last line.
// ---
struct It {
    n: usize,
    at: usize,
}

impl Iterator for It {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        if self.at >= self.n {
            return None;
        }
        self.at += 1;
        Some(self.at)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.n - self.at;
        (left, Some(left))
    }
}

impl ExactSizeIterator for It {}

struct Shouty {
    n: usize,
    at: usize,
}

impl Iterator for Shouty {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        if self.at >= self.n {
            return None;
        }
        self.at += 1;
        Some(self.at)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (4, Some(4))
    }
}

impl ExactSizeIterator for Shouty {
    fn len(&self) -> usize {
        9
    }
}

fn main() {
    let mut it = It { n: 3, at: 0 };
    println!("{}", it.len());
    println!("{:?}", it.next());
    println!("{}", it.len());
    let shouty = Shouty { n: 4, at: 0 };
    println!("{}", shouty.len());
}
