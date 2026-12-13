// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// The same loop as `for_user_into_iterator.rs` with the trait imported: rustc's
// prelude already puts `IntoIterator` in scope, so a `use` of it changes nothing,
// and this build resolves the shipped trait both ways and prints the same `6`.
// ---
use core::iter::IntoIterator;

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

struct Bag {
    v: Vec<u32>,
}

impl IntoIterator for Bag {
    type Item = u32;
    type IntoIter = Countdown;
    fn into_iter(self) -> Countdown {
        Countdown { n: self.v.len() as u32 }
    }
}

fn main() {
    let b = Bag { v: vec![1, 2, 3] };
    let mut total = 0;
    for x in b {
        total += x;
    }
    println!("{}", total);
}
