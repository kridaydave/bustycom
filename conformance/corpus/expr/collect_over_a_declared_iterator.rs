// kind = "pass"
// stdout = "3\nab\ncd\nef\n3\n0\n1\n2\n"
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
// The same value bound to a name first, and the iterator built in place, are the
// two shapes beside it: they took the ordinary position's answer and compiled
// before this, which is what made the method-returned spelling look like a
// lifetime defect. It is not: a named `'a` on the method refuses identically.
// ---
pub struct Words<'a>(&'a [&'a str], usize);

impl<'a> Iterator for Words<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<&'a str> {
        if self.1 < self.0.len() {
            let word = self.0[self.1];
            self.1 += 1;
            Some(word)
        } else {
            None
        }
    }
}

pub struct Line {
    words: Vec<&'static str>,
}

impl Line {
    pub fn iter(&self) -> Words<'_> {
        Words(&self.words, 0)
    }
}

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
    let fields: Vec<&str> = Words(&["ab", "cd", "ef"], 0).collect();
    println!("{}", fields.len());
    for field in fields {
        println!("{}", field);
    }

    let clock = Clock { stop: 3 };
    let ticks: Vec<i64> = clock.ticks().collect();
    println!("{}", ticks.len());
    for tick in ticks {
        println!("{}", tick);
    }
}
