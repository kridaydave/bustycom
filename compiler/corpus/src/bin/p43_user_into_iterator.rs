// `for x in bag` over a container whose walk is its own `impl IntoIterator`: the
// loop is `bag.into_iter()` and then the user's `next`, so the item type and the
// iterator are both the program's own. rustc's prelude puts the trait in scope, so
// no `use` is written and none is needed here.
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
