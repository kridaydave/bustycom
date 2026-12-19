// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The fully qualified spelling, `<Countdown as IntoIterator>::into_iter(c)`. rustc
// dispatches it through the *trait*, not by looking the name up on the type: the
// member takes a receiver, so the call is that method with the receiver written as its
// first argument — which is why the declaration's blanket
// `impl<I: Iterator> IntoIterator for I` answers it even though no associated function
// of that name exists for `Countdown`.
//
// The chain's consumer is `count()` so the program's answer is a number the two
// compilers can be compared on without a second loop in the way.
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
    let it = <Countdown as IntoIterator>::into_iter(c);
    println!("{}", it.count());
}
