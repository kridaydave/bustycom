// kind = "error"
// code = "E0277"
//
// The negative half of `collect` over a declared iterator: the receiver is no
// demand on the collection, so the refusal moves to the item the collection can
// actually be built from — `Vec<String>` from an iterator over `i64` is
// `FromIterator`'s bound failing, which is rustc's E0277 and this build's own
// sentence. A build that accepted any collection on any iterator would print a
// vector rustc never builds, which is an answer no diagnostic catches.
// ---
pub struct Countdown {
    next: i64,
    stop: i64,
}

impl Iterator for Countdown {
    type Item = i64;
    fn next(&mut self) -> Option<i64> {
        if self.next < self.stop {
            let value = self.next;
            self.next += 1;
            Some(value)
        } else {
            None
        }
    }
}

pub struct Clock {
    stop: i64,
}

impl Clock {
    pub fn ticks(&self) -> Countdown {
        Countdown { next: 0, stop: self.stop }
    }
}

fn main() {
    let clock = Clock { stop: 2 };
    let words: Vec<String> = clock.ticks().collect();
    println!("{:?}", words);
}
