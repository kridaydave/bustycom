// `collect` over an iterator the crate declares and a method hands back — csv
// 1.4.0's `let fields: Vec<&str> = self.iter().collect()`
// (`src/string_record.rs:72:33`), where `StringRecordIter` wraps
// `ByteRecordIter`. rustc unifies the collection with the iterator's `Item`, so
// the receiver must not be held against it: the elided method, the same with a
// named `'a`, the value bound to a name first, the iterator built in place, and a
// declared iterator that owns its state.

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
    words: [&'static str; 3],
}

impl Line {
    fn iter(&self) -> Words<'_> {
        Words(&self.words, 0)
    }

    fn iter_named<'a>(&'a self) -> Words<'a> {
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
    fn ticks(&self) -> Countdown {
        Countdown { next: 0, stop: self.stop }
    }
}

fn show(fields: &[&str]) {
    println!("{}", fields.len());
    for field in fields {
        println!("{}", field);
    }
}

fn main() {
    let line = Line { words: ["ab", "cd", "ef"] };
    let elided: Vec<&str> = line.iter().collect();
    show(&elided);
    let named: Vec<&str> = line.iter_named().collect();
    show(&named);
    let bound = line.iter();
    let from_binding: Vec<&str> = bound.collect();
    show(&from_binding);
    let written = line.iter().collect::<Vec<&str>>();
    show(&written);
    let tail: Vec<&str> = Words(&line.words, 1).collect();
    show(&tail);

    let clock = Clock { stop: 3 };
    let ticks: Vec<i64> = clock.ticks().collect();
    println!("{}", ticks.len());
    for tick in ticks {
        println!("{}", tick);
    }
}
