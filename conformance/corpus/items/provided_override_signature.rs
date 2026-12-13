// kind = "pass"
// stdout = "6\n0\n"
// exit = 0
// ---
//
// An override of a provided method keeps compiling where its signature is the
// provided one: `Iterator::size_hint` answers `(usize, Option<usize>)`, and the
// tuple it hands back is read field by field, so the check that refuses a wrong
// signature does not touch a right one.
struct Countdown {
    left: usize,
}

impl Iterator for Countdown {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        if self.left == 0 {
            None
        } else {
            self.left = self.left - 1;
            Some(self.left + 1)
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

fn main() {
    let mut total = 0usize;
    let mut walk = Countdown { left: 3 };
    while let Some(value) = walk.next() {
        total = total + value;
    }
    let bounds = walk.size_hint();
    println!("{}", total);
    println!("{}", bounds.0);
}
