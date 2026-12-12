// kind = "pass"
// stdout = "step 3\nstep 2\nstep 1\nleft 0\n"
// exit = 0
//
// The same iterator walked by hand: a `while let` on `c.next()` is the shape a `for`
// loop desugars to, and it reads the iterator's own state afterwards — the countdown
// is used up, so `left` is zero and the loop can have run neither one turn too many
// nor one too few.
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

fn main() {
    let mut c = Countdown { n: 3 };
    while let Some(v) = c.next() {
        println!("step {}", v);
    }
    println!("left {}", c.n);
}
