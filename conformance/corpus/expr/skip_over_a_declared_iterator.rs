// kind = "pass"
// stdout = "[2, 3, 4]\n[1, 2]\n"
// exit = 0
//
// `skip` on a type whose `impl Iterator` the crate declares. rustc resolves it as
// `Iterator`'s provided method and answers a `Skip<Self>` adaptor; this build has
// no adaptor value to hand back, so the value is a chain source and the step
// materialises — the same answer `v.iter().skip(2)` already has over a sequence.
// anyhow's `Error::chain().skip(1)` is the shape (`src/fmt.rs:12`), where the
// receiver is its own two-element walk and there is no sequence to root it in.
//
// Two spellings in one program: the step inside a `for` head, and a step whose
// answer is carried on through `take` and `collect` — so a build that answered
// the loop and not the value would print the first line and not the second.
// ---
struct Counter {
    n: usize,
    end: usize,
}

impl Iterator for Counter {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        if self.n >= self.end {
            return None;
        }
        let value = self.n;
        self.n = self.n + 1;
        Some(value)
    }
}

fn main() {
    let c = Counter { n: 0, end: 5 };
    let mut seen: Vec<usize> = Vec::new();
    for x in c.skip(2) {
        seen.push(x);
    }
    println!("{:?}", seen);
    let d = Counter { n: 0, end: 5 };
    let taken: Vec<usize> = d.skip(1).take(2).collect();
    println!("{:?}", taken);
}
