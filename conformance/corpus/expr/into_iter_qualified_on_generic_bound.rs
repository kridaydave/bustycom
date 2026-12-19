// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// `<I as IntoIterator>::into_iter(i)` inside a body bounded by the trait rather than
// on a concrete type. The body is checked at the instantiation the caller supplies, so
// `I` is the declared iterator here and the blanket impl answers both the type and the
// call: `IntoIter` is `I` itself, and the loop walks the same three items.
//
// The bound's own iterator type is what the `for` head asks `next` of, so this also
// pins that the projection `<I as IntoIterator>::IntoIter` is the parameter's own
// projection — the identity no impl row answers separately.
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

fn total<I: IntoIterator<Item = u32>>(i: I) -> u32 {
    let mut n = 0;
    for x in <I as IntoIterator>::into_iter(i) {
        n += x;
    }
    n
}

fn main() {
    let c = Countdown { n: 3 };
    println!("{}", total(c));
}
