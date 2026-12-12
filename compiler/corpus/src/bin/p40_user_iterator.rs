// The user-implementable iterator protocol: a struct with its own
// `impl Iterator` is walked by `for`, by `while let` and by `?`, and every turn
// runs the type's own `next`. Each loop prints per turn, so a loop that ran its
// body the wrong number of times prints the wrong lines rather than the wrong
// total, and the iterator's state is read after the walk to show it was used up.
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

impl DoubleEndedIterator for Countdown {
    fn next_back(&mut self) -> Option<u32> {
        if self.n == 0 {
            return None;
        }
        let last = self.n;
        self.n = self.n - 1;
        Some(last)
    }
}

impl core::iter::FusedIterator for Countdown {}

struct Pair {
    a: u32,
    b: u32,
}

struct Pairs {
    left: u32,
}

impl Iterator for Pairs {
    type Item = Pair;

    fn next(&mut self) -> Option<Pair> {
        if self.left == 0 {
            return None;
        }
        self.left = self.left - 1;
        Some(Pair { a: self.left, b: self.left + 10 })
    }
}

fn take(c: &mut Countdown) -> Option<u32> {
    let v = c.next()?;
    Some(v * 10)
}

fn backwards<I: DoubleEndedIterator<Item = u32>>(it: I) -> u32 {
    let mut total = 0;
    for v in it.rev() {
        total = total + v;
    }
    total
}

fn sum(c: Countdown) -> u32 {
    let mut total = 0;
    for v in c {
        total = total + v;
    }
    total
}

fn main() {
    let c = Countdown { n: 3 };
    for v in c {
        println!("for {}", v);
    }

    let mut d = Countdown { n: 3 };
    while let Some(v) = d.next() {
        println!("while {}", v);
    }
    println!("left {}", d.n);

    let mut e = Countdown { n: 2 };
    println!("{:?}", take(&mut e));
    println!("{:?}", take(&mut e));
    println!("{:?}", take(&mut e));

    let empty = Countdown { n: 0 };
    let mut turns = 0;
    for v in empty {
        turns = turns + 1;
        println!("{}", v);
    }
    println!("turns {}", turns);

    let p = Pairs { left: 2 };
    for pair in p {
        println!("pair {} {}", pair.a, pair.b);
    }

    println!("sum {}", sum(Countdown { n: 4 }));

    let counting = Countdown { n: 6 };
    let mut odds = 0;
    for v in counting {
        if v == 4 {
            continue;
        }
        if v == 2 {
            break;
        }
        odds = odds + v;
        println!("kept {}", v);
    }
    println!("odds {}", odds);

    let counting_down = Countdown { n: 3 };
    for v in counting_down.rev() {
        println!("back {}", v);
    }

    let reversed = Countdown { n: 4 };
    println!("backwards {}", backwards(reversed));
}
