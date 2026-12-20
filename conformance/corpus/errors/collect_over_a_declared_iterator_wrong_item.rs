// kind = "error"
// code = "E0277"
//
// The negative half of `collect` over a declared iterator: the receiver is no
// demand on the collection, so the refusal moves to the item the collection can
// actually be built from — `Vec<u64>` from an iterator over `&str` is
// `FromIterator`'s bound failing, which is rustc's E0277 and this build's own
// sentence. A build that accepted any collection on any iterator would print a
// vector rustc never builds, which is an answer no diagnostic catches.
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

fn main() {
    let line = Line { words: vec!["ab", "cd"] };
    let counts: Vec<u64> = line.iter().collect();
    println!("{:?}", counts);
}
