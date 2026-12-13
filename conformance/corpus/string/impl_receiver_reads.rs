// kind = "pass"
// stdout = "2 1\n"
// exit = 0
//
// A builtin receiver that reads through the reference: `self.len()` and
// `self.as_str().chars()` reach the string the caller owns, so the counts come from
// the caller's bytes rather than from a copy of the receiver. A `&self` method that
// only answers a constant could be right with a receiver that was never borrowed.
// ---
trait Count {
    fn vowels(&self) -> usize;
    fn len_label(&self) -> usize;
}

impl Count for String {
    fn vowels(&self) -> usize {
        let mut n = 0;
        for c in self.as_str().chars() {
            if c == 'a' {
                n = n + 1;
            }
            if c == 'e' {
                n = n + 1;
            }
        }
        n
    }

    fn len_label(&self) -> usize {
        self.len() - self.as_str().len() + 1
    }
}

fn main() {
    let s = String::from("stream");
    println!("{} {}", s.vowels(), s.len_label());
}
