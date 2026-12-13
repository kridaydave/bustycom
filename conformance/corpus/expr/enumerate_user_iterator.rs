// kind = "pass"
// stdout = "0 1\n2 3\n3 4\n0 1\n1 2\n2 3\n16\n"
// exit = 0
//
// `enumerate()` over a value whose type has its own `impl Iterator`. rustc's `Enumerate` is an adapter value holding the count; this build has no adapter value to hold, so the loop is the pair built where it reads it, with the count held before the increment so a `continue` in the body cannot make two turns share a number. That `continue` is why the indices read `0 2 3` and not `0 1 2`.
//
// Three shapes in one program: the pair pattern, one binding taking the tuple whole, and the call written inside a `&self` method (`c.reset().enumerate()`), which is how an adapter like anstyle reaches it.
// ---
struct Counter {
    n: u32,
    end: u32,
}

impl Counter {
    fn reset(&self) -> Counter {
        Counter { n: self.n, end: self.end }
    }
}

impl Iterator for Counter {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.n == self.end {
            return None;
        }
        self.n = self.n + 1;
        Some(self.n)
    }
}

fn total(c: &Counter) -> u32 {
    let mut sum = 0;
    for (i, v) in c.reset().enumerate() {
        sum = sum + i as u32 + v;
    }
    sum
}

fn main() {
    let c = Counter { n: 0, end: 4 };
    for (i, v) in c.enumerate() {
        if v == 2 {
            continue;
        }
        println!("{} {}", i, v);
    }
    let c2 = Counter { n: 0, end: 3 };
    for p in c2.enumerate() {
        println!("{} {}", p.0, p.1);
    }
    println!("{}", total(&Counter { n: 0, end: 4 }));
}
