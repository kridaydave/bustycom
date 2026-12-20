// kind = "pass"
// stdout = "3\n0\n1\n2\n3\n0\n1\n2\n3\n0\n1\n2\n"
// exit = 0
//
// `collect` over an iterator a **method** returns, where the crate declares the
// iterator's struct: csv 1.4.0's `let fields: Vec<&str> = self.iter().collect()`
// (`src/string_record.rs:72:33`, `StringRecordIter` wrapping `ByteRecordIter`).
// rustc unifies the collection with the iterator's `Item` and never with the
// iterator, so a receiver that already is an iterator is no demand on the
// collection — the collection's type reached the receiver check and refused a
// program rustc runs (`expected Vec<&str>, found StringRecordIter`).
//
// The same value bound to a name first, and the iterator written in place, are
// the two shapes beside it: they took the ordinary position's answer and compiled
// before this, which is what made the method-returned spelling look like a
// lifetime defect. It is not: a named `'a` on the method refuses identically.
//
// The iterator owns the state its method gives it, so the case is about the
// receiver's answer and not about the borrows the item is read through — csv's
// borrowed form is pinned in `compiler/corpus/src/bin/p95_…`, where both
// compilers run the program natively.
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

    pub fn ticks_named<'a>(&'a self) -> Countdown {
        Countdown { next: 0, stop: self.stop }
    }
}

fn show(ticks: &[i64]) {
    println!("{}", ticks.len());
    for tick in ticks {
        println!("{}", tick);
    }
}

fn main() {
    let clock = Clock { stop: 3 };
    let collected: Vec<i64> = clock.ticks().collect();
    show(&collected);
    let named: Vec<i64> = clock.ticks_named().collect();
    show(&named);
    let bound = clock.ticks();
    let from_binding: Vec<i64> = bound.collect();
    show(&from_binding);
}
