// kind = "pass"
// stdout = "step 3\nstep 2\nstep 1\n"
// exit = 0
//
// `for v in c` over a type with its own `impl Iterator`: the loop is the user's
// `next` desugared, so every turn runs the body once with the value that `next`
// answered. The iterator counts down from three and the body prints its step, which
// is what tells a loop that walks the user's `next` from one that iterates nothing
// and from one that iterates once.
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
    let c = Countdown { n: 3 };
    for v in c {
        println!("step {}", v);
    }
}
